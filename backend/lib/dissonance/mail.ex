defmodule Dissonance.Mail do
  @moduledoc """
  The only door out for transactional e-mail. Controllers and contexts call
  `deliver/3`; nothing else talks to the provider.

      Dissonance.Mail.deliver(:password_reset, %{to: {name, address}, link: url}, user_id: id)

  What it does for the caller:

    * builds the message from `Dissonance.Mail.Template`;
    * sends it through `Dissonance.Mailer` (Resend when `RESEND_API_KEY` is set, SMTP
      when `SMTP_HOST` is, otherwise nothing leaves the server);
    * retries transient failures (network, 5xx, rate limit) with the SAME
      `Idempotency-Key`, so a retry can never produce a second e-mail;
    * turns the provider's answer into a short reason (`t:error/0`) the caller can act on;
    * records the provider's message id so the webhooks (`Dissonance.Mail.Webhook`) can
      follow it to delivery;
    * logs what happened WITHOUT the API key, the link, or the recipient's address.

  ## Three different facts

  `{:ok, %{id: id}}` means the provider ACCEPTED the message. It does not mean it was
  delivered: that arrives later, as a webhook, and is stored in `mail_deliveries`.
  `{:error, reason}` means the provider refused it (or could not be reached) and
  nothing was sent.
  """
  require Logger

  alias Dissonance.{Mailer, Repo}
  alias Dissonance.Mail.{Delivery, Template}

  @type error ::
          :not_configured
          | :invalid_api_key
          | :domain_not_verified
          | :invalid_sender
          | :invalid_recipient
          | :rate_limited
          | :quota_exceeded
          | :unavailable
          | :rejected

  # Waits between attempts after a transient failure (so: up to 3 attempts).
  @default_backoff_ms [500, 1_500]
  @timeout_ms 10_000

  @doc """
  Sends one message. `assigns` are those of `Dissonance.Mail.Template.build/2`
  (`:to` and `:link` are required). Options: `:user_id` (who it is for, kept for
  diagnostics) and `:idempotency_key` (defaults to a fresh random one).
  """
  @spec deliver(atom(), map(), keyword()) :: {:ok, %{id: String.t() | nil}} | {:error, error()}
  def deliver(kind, assigns, opts \\ []) do
    user_id = opts[:user_id]
    key = opts[:idempotency_key] || random_key()

    email =
      kind
      |> Template.build(assigns)
      |> Swoosh.Email.put_provider_option(:idempotency_key, key)
      |> Swoosh.Email.put_provider_option(:tags, [%{name: "kind", value: Atom.to_string(kind)}])
      |> Swoosh.Email.put_private(:client_options, receive_timeout: @timeout_ms, retry: false)

    case attempt(email, backoff()) do
      {:ok, id} ->
        Logger.info("[Mail] accepted kind=#{kind} provider_id=#{id || "-"} user=#{user_id || "-"}")
        record(kind, id, user_id)
        {:ok, %{id: id}}

      {:error, reason, hint} ->
        Logger.error("[Mail] failed kind=#{kind} reason=#{reason} #{hint} user=#{user_id || "-"}")
        {:error, reason}
    end
  end

  defp attempt(email, backoff) do
    case Mailer.deliver(email) do
      {:ok, result} ->
        {:ok, message_id(result)}

      {:error, raw} ->
        {reason, hint} = classify(raw)

        case {transient?(reason), backoff} do
          {true, [wait | rest]} ->
            Logger.warning("[Mail] transient failure reason=#{reason} #{hint}, retrying in #{wait}ms")
            Process.sleep(wait)
            attempt(email, rest)

          _ ->
            {:error, reason, hint}
        end
    end
  end

  defp message_id(%{id: id}) when is_binary(id), do: id
  defp message_id(_), do: nil

  defp transient?(reason), do: reason in [:unavailable, :rate_limited]

  @doc false
  # Provider answer -> `{reason, "status=.. name=.."}`. Only the status and the
  # provider's error NAME are ever logged: its free-text message can quote the
  # recipient's address.
  def classify(:not_configured), do: {:not_configured, ""}

  def classify({status, %{"name" => name} = body}) when is_integer(status) do
    message = to_string(body["message"] || "")
    {by_status(status, name, message), "status=#{status} name=#{name}"}
  end

  def classify({status, _body}) when is_integer(status),
    do: {by_status(status, "", ""), "status=#{status}"}

  # Network failure, timeout, anything unexpected.
  def classify(other), do: {:unavailable, "transport=#{transport_name(other)}"}

  defp by_status(401, _name, _msg), do: :invalid_api_key
  defp by_status(_, name, _msg) when name in ["invalid_api_key", "restricted_api_key", "missing_api_key"], do: :invalid_api_key
  defp by_status(_, "invalid_from_address", _msg), do: :invalid_sender
  defp by_status(_, name, _msg) when name in ["daily_quota_exceeded", "monthly_quota_exceeded"], do: :quota_exceeded
  defp by_status(429, _name, _msg), do: :rate_limited
  defp by_status(403, _name, msg), do: if(msg =~ ~r/domain/i, do: :domain_not_verified, else: :rejected)

  defp by_status(status, _name, msg) when status in [400, 422] do
    cond do
      msg =~ ~r/domain/i and msg =~ ~r/verif/i -> :domain_not_verified
      msg =~ ~r/`from`|from address/i -> :invalid_sender
      msg =~ ~r/`to`|to address|recipient/i -> :invalid_recipient
      true -> :rejected
    end
  end

  defp by_status(status, _name, _msg) when status >= 500, do: :unavailable
  defp by_status(_, _name, _msg), do: :rejected

  defp transport_name(%{__struct__: mod}), do: inspect(mod)
  defp transport_name(atom) when is_atom(atom), do: atom
  defp transport_name(_), do: "unknown"

  # The provider's message id, so its webhooks can be matched to a row. A failure to
  # write it must never turn a delivered e-mail into an error.
  defp record(_kind, nil, _user_id), do: :ok

  defp record(kind, id, user_id) do
    Repo.insert!(
      %Delivery{provider_id: id, kind: Atom.to_string(kind), user_id: user_id},
      # A webhook can win the race against this insert (it then created the row with
      # kind "unknown"): fill in who it was for, keep the status it already reached.
      on_conflict: {:replace, [:kind, :user_id]},
      conflict_target: :provider_id
    )

    :ok
  rescue
    e -> Logger.warning("[Mail] could not record provider_id=#{id}: #{Exception.message(e)}")
  end

  defp backoff, do: Application.get_env(:dissonance, :mail_retry_backoff_ms, @default_backoff_ms)

  defp random_key, do: :crypto.strong_rand_bytes(16) |> Base.url_encode64(padding: false)
end
