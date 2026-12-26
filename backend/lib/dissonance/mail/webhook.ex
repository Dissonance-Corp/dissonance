defmodule Dissonance.Mail.Webhook do
  @moduledoc """
  Resend's delivery webhooks (they are delivered by Svix, hence the `svix-*` headers).

  `verify/3` checks the signature before anything else is looked at; `apply_event/1`
  then moves the matching `mail_deliveries` row forward.

  ## Signature

  Resend signs `"{svix-id}.{svix-timestamp}.{raw body}"` with HMAC-SHA256, keyed with
  the base64 part of the endpoint's secret (`whsec_...`, from `RESEND_WEBHOOK_SECRET`),
  and sends `svix-signature: v1,<base64> v1,<base64> ...` (several while a secret is
  being rotated). We accept the request if ANY of them matches, compared in constant
  time, and only if the timestamp is within five minutes (replay protection).

  ## Events and states

  `accepted` (our own record) < `sent` < `delayed` < `delivered` < `bounced` / `failed`
  < `complained`. A row only ever moves up, so an event that arrives late or twice (the
  provider retries) cannot undo a later one. Opened/clicked events are acknowledged and
  ignored.

  Nothing about the recipient is stored: only the status, and the bounce category.
  """
  import Ecto.Query, warn: false

  require Logger

  alias Dissonance.Mail.Delivery
  alias Dissonance.Repo

  # Svix's own tolerance.
  @tolerance_seconds 300

  @ranks %{
    "email.sent" => {"sent", 1},
    "email.delivery_delayed" => {"delayed", 2},
    "email.delivered" => {"delivered", 3},
    "email.bounced" => {"bounced", 4},
    "email.failed" => {"failed", 4},
    "email.complained" => {"complained", 5}
  }

  @doc """
  `headers` is the request's `%{"svix-id" => .., "svix-timestamp" => .., "svix-signature" => ..}`.
  `:ok | {:error, :not_configured | :invalid_signature | :stale}`.
  """
  def verify(raw_body, headers, now \\ System.os_time(:second)) when is_binary(raw_body) do
    with {:ok, key} <- secret(),
         %{"svix-id" => id, "svix-timestamp" => ts, "svix-signature" => sigs} <- headers,
         {ts_int, ""} <- Integer.parse(ts) do
      if abs(now - ts_int) > @tolerance_seconds do
        {:error, :stale}
      else
        expected = :crypto.mac(:hmac, :sha256, key, "#{id}.#{ts}.#{raw_body}") |> Base.encode64()

        if sigs |> String.split(" ", trim: true) |> Enum.any?(&matches?(&1, expected)),
          do: :ok,
          else: {:error, :invalid_signature}
      end
    else
      {:error, :not_configured} -> {:error, :not_configured}
      _ -> {:error, :invalid_signature}
    end
  end

  defp matches?("v1," <> sig, expected), do: Plug.Crypto.secure_compare(sig, expected)
  defp matches?(_, _), do: false

  defp secret do
    case Application.get_env(:dissonance, :resend_webhook_secret) do
      "whsec_" <> b64 ->
        case Base.decode64(b64) do
          {:ok, key} -> {:ok, key}
          :error -> {:error, :not_configured}
        end

      _ ->
        {:error, :not_configured}
    end
  end

  @doc """
  Applies a (verified) event. `:ok` for every well-formed event, including the ones we
  ignore; `{:error, :malformed}` for a payload without a type or message id.
  """
  def apply_event(%{"type" => type, "data" => %{"email_id" => provider_id} = data})
      when is_binary(type) and is_binary(provider_id) do
    case Map.fetch(@ranks, type) do
      {:ok, {status, rank}} ->
        move_to(provider_id, status, rank, detail(data))
        Logger.info("[Mail] event #{type} provider_id=#{provider_id}")
        :ok

      :error ->
        :ok
    end
  end

  def apply_event(_), do: {:error, :malformed}

  # One statement, so two events at once cannot interleave: the row is created if the
  # webhook beat our own insert (kind and user are filled in by `Dissonance.Mail`), and
  # an existing row is only updated when this event is further along.
  defp move_to(provider_id, status, rank, detail) do
    Repo.insert!(
      %Delivery{provider_id: provider_id, kind: "unknown", status: status, status_rank: rank, detail: detail},
      on_conflict:
        from(d in Delivery,
          where: d.status_rank < ^rank,
          update: [set: [status: ^status, status_rank: ^rank, detail: ^detail, updated_at: ^now()]]
        ),
      conflict_target: :provider_id,
      # An event older than the state already stored updates nothing: that is expected
      # (events arrive late and twice), not an error to answer 500 to.
      allow_stale: true
    )
  end

  # The bounce category (e.g. "Permanent"), never the provider's free text: that can
  # quote the recipient's address.
  defp detail(%{"bounce" => %{"type" => type}}) when is_binary(type), do: String.slice(type, 0, 60)
  defp detail(_), do: nil

  defp now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
