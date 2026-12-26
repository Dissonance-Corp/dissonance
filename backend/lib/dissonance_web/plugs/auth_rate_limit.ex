defmodule DissonanceWeb.AuthRateLimit do
  @moduledoc """
  Throttles password sign-in / registration.

  - Per client IP (`X-Forwarded-For` is trusted only with `TRUST_PROXY=true`,
    otherwise anyone could dodge the limit by rotating that header).
  - Per account (`check_account/1`, called by the controller), so one
    account can't be brute-forced from many IPs. A device the account already
    trusts doesn't count against it (see `PasswordAuthController`).
  """
  use PlugAttack
  import Plug.Conn

  # Shared with the per-user limits: kept in Redis, so a restart doesn't reset them.
  @storage {Dissonance.RateLimit.Storage, Dissonance.RateLimit.Ets}

  rule "password login per ip", conn do
    if conn.path_info == ["auth", "password", "login"] do
      throttle({:login_ip, client_ip(conn)},
        period: 60_000,
        limit: limit(:login_per_minute, 20),
        storage: @storage
      )
    end
  end

  rule "login code per ip", conn do
    if conn.path_info == ["auth", "password", "login", "verify"] do
      throttle({:code_ip, client_ip(conn)},
        period: 60_000,
        limit: limit(:login_per_minute, 20),
        storage: @storage
      )
    end
  end

  rule "registration per ip", conn do
    if conn.path_info == ["auth", "password", "register"] do
      throttle({:register_ip, client_ip(conn)},
        period: 600_000,
        limit: limit(:register_per_10_minutes, 10),
        storage: @storage
      )
    end
  end

  rule "password recovery per ip", conn do
    if conn.path_info in [
         ["auth", "password", "forgot"],
         ["auth", "password", "reset"],
         ["auth", "password", "reset", "check"]
       ] do
      throttle({:recovery_ip, client_ip(conn)},
        period: 600_000,
        limit: limit(:recovery_per_10_minutes, 20),
        storage: @storage
      )
    end
  end

  # The Cast Receiver (a TV behind a home's address): signing in is the only guessable step.
  rule "screen cast receiver authorize per ip", conn do
    if conn.path_info == ["api", "screen-cast", "receiver", "authorize"] do
      throttle({:screen_cast_authorize_ip, client_ip(conn)},
        period: 60_000,
        limit: limit(:cast_authorize_per_minute, 30),
        storage: @storage
      )
    end
  end

  def block_action(conn, _data, _opts) do
    Dissonance.Security.record(:throttled, client_ip(conn))

    conn
    |> put_resp_content_type("application/json")
    |> send_resp(
      :too_many_requests,
      ~s({"error":"too many attempts — wait a minute and try again"})
    )
    |> halt()
  end

  @doc """
  10 sign-in attempts per account per 5 minutes, from any IP. `account` is the user's id when
  the typed name or address belongs to someone (so the username and the e-mail share one
  count), otherwise the typed text. `:ok | :blocked`.
  """
  def check_account({:user, user_id}) when is_binary(user_id), do: throttle_account({:login_account, user_id})

  def check_account(typed) when is_binary(typed),
    do: throttle_account({:login_user, typed |> String.trim() |> String.downcase()})

  def check_account(_), do: :ok

  defp throttle_account(key) do
    case PlugAttack.Rule.throttle(key, period: 300_000, limit: 10, storage: @storage) do
      {:block, _} -> :blocked
      _ -> :ok
    end
  end

  @doc """
  The e-mailed code can be guessed 5 times per step (see `DeviceChallenge`); this also
  holds each browser to 10 tries per 10 minutes, whatever it does to get a fresh step.
  `:ok | :blocked`.
  """
  def check_code(conn) do
    key = {:code_client, client_ip(conn)}

    case PlugAttack.Rule.throttle(key, period: 600_000, limit: limit(:code_per_10_minutes, 10), storage: @storage) do
      {:block, _} -> :blocked
      _ -> :ok
    end
  end

  @recovery_gap_ms 60_000

  @doc "Seconds between two recovery e-mails to the same address."
  def recovery_gap_seconds, do: div(@recovery_gap_ms, 1000)

  @doc """
  At most one recovery request per address per minute -- the same for every address, so
  the answer tells nothing about which ones have an account. `:ok`, or
  `{:wait, seconds}` with the time left. The minute starts at the request that was let
  through; a refused one does not push it back. Backed by the same storage as the
  other limits (entries expire on their own).
  """
  def check_recovery_gap(identifier) when is_binary(identifier) do
    {mod, name} = @storage
    key = {:recovery_gap, identifier |> String.trim() |> String.downcase()}
    now = System.system_time(:millisecond)

    case mod.read(name, key, now) do
      {:ok, until} when until > now ->
        {:wait, max(1, ceil((until - now) / 1000))}

      _ ->
        until = now + @recovery_gap_ms
        :ok = mod.write(name, key, until, until)
        :ok
    end
  end

  @doc """
  3 recovery e-mails per address per hour, however many IPs ask (a victim's inbox
  must not be flooded). `:ok | :blocked`.
  """
  def check_recovery(identifier) when is_binary(identifier) do
    key = {:recovery_user, identifier |> String.trim() |> String.downcase()}

    case PlugAttack.Rule.throttle(key, period: 3_600_000, limit: 3, storage: @storage) do
      {:block, _} -> :blocked
      _ -> :ok
    end
  end

  # Per-IP limits are configurable (`config :dissonance, DissonanceWeb.AuthRateLimit`);
  # tests raise them since every test request comes from 127.0.0.1.
  defp limit(key, default) do
    :dissonance |> Application.get_env(__MODULE__, []) |> Keyword.get(key, default)
  end

  @doc "The client address used for per-IP limits (see `DissonanceWeb.ClientIP`)."
  def client_ip(conn), do: DissonanceWeb.ClientIP.get(conn)
end
