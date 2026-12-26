defmodule Dissonance.Accounts.NativeAuth do
  @moduledoc """
  One-time codes for the native desktop sign-in (RFC 8252 loopback + PKCE).

  Flow:
    1. The desktop app listens on `127.0.0.1:<port>` and opens
       `/auth/desktop/google?port=&state=&code_challenge=` in the browser.
    2. After Google, the callback mints a short-lived, single-use code bound
       to the user and the PKCE challenge, and redirects the browser to
       `http://127.0.0.1:<port>/callback?code=&state=`.
    3. The app POSTs `code` + `code_verifier` to `/auth/desktop/exchange`;
       only then is a session token created and returned (in the response
       body — it never appears in a URL, the browser history or the OS).

  Codes live in a private ETS table owned by this process; `take/1` is
  atomic, so a code can be redeemed at most once.
  """

  use GenServer

  @table __MODULE__
  @ttl_ms 120_000
  @sweep_ms 60_000

  # -- public API ------------------------------------------------------------

  def start_link(_opts), do: GenServer.start_link(__MODULE__, :ok, name: __MODULE__)

  @doc "Mints a single-use code for `user_id`, bound to the PKCE `challenge`."
  def mint(user_id, challenge) when is_binary(user_id) and is_binary(challenge) do
    code = :crypto.strong_rand_bytes(32) |> Base.url_encode64(padding: false)
    expires = System.monotonic_time(:millisecond) + @ttl_ms
    GenServer.call(__MODULE__, {:put, code, {user_id, challenge, expires}})
    code
  end

  @doc """
  Redeems `code` with the PKCE `verifier`. Returns `{:ok, user_id}` or
  `{:error, reason}`. The code is consumed even when the verifier is wrong.
  """
  def redeem(code, verifier) when is_binary(code) and is_binary(verifier) do
    case GenServer.call(__MODULE__, {:take, code}) do
      nil ->
        {:error, :invalid_code}

      {user_id, challenge, expires} ->
        cond do
          System.monotonic_time(:millisecond) > expires ->
            {:error, :expired}

          not Plug.Crypto.secure_compare(challenge(verifier), challenge) ->
            {:error, :bad_verifier}

          true ->
            {:ok, user_id}
        end
    end
  end

  def redeem(_, _), do: {:error, :invalid_code}

  @doc "S256 PKCE challenge for a verifier (base64url, no padding)."
  def challenge(verifier),
    do: :crypto.hash(:sha256, verifier) |> Base.url_encode64(padding: false)

  @doc "PKCE challenges are 43 base64url chars (SHA-256)."
  def valid_challenge?(c) when is_binary(c), do: Regex.match?(~r/\A[A-Za-z0-9_-]{43}\z/, c)
  def valid_challenge?(_), do: false

  @doc "Loopback ports we redirect to (unprivileged only)."
  def valid_port?(p) when is_integer(p), do: p in 1024..65535

  def valid_port?(p) when is_binary(p) do
    case Integer.parse(p) do
      {n, ""} -> valid_port?(n)
      _ -> false
    end
  end

  def valid_port?(_), do: false

  @doc "Client `state` echoed back verbatim: short, URL-safe."
  def valid_state?(s) when is_binary(s), do: Regex.match?(~r/\A[A-Za-z0-9_-]{8,128}\z/, s)
  def valid_state?(_), do: false

  # -- GenServer ---------------------------------------------------------------

  @impl true
  def init(:ok) do
    :ets.new(@table, [:set, :protected, :named_table])
    Process.send_after(self(), :sweep, @sweep_ms)
    {:ok, nil}
  end

  @impl true
  def handle_call({:put, code, entry}, _from, state) do
    :ets.insert(@table, {code, entry})
    {:reply, :ok, state}
  end

  def handle_call({:take, code}, _from, state) do
    reply =
      case :ets.take(@table, code) do
        [{^code, entry}] -> entry
        [] -> nil
      end

    {:reply, reply, state}
  end

  @impl true
  def handle_info(:sweep, state) do
    now = System.monotonic_time(:millisecond)
    :ets.select_delete(@table, [{{:_, {:_, :_, :"$1"}}, [{:<, :"$1", now}], [true]}])
    Process.send_after(self(), :sweep, @sweep_ms)
    {:noreply, state}
  end
end
