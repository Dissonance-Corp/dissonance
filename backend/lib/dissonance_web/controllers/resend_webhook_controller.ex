defmodule DissonanceWeb.ResendWebhookController do
  @moduledoc """
  POST /api/webhooks/resend -- delivery events from the e-mail provider.

  Public (the provider has no session), so the signature is the only thing that makes a
  request trustworthy: it is checked first, and a request that fails it is rejected
  without being looked at. See `Dissonance.Mail.Webhook`.
  """
  use DissonanceWeb, :controller

  require Logger

  alias Dissonance.Mail.Webhook

  def create(conn, params) do
    headers = Map.new(~w(svix-id svix-timestamp svix-signature), &{&1, header(conn, &1)}) |> Map.reject(fn {_, v} -> is_nil(v) end)

    case Webhook.verify(conn.assigns[:raw_body] || "", headers) do
      :ok ->
        case Webhook.apply_event(params) do
          :ok -> send_resp(conn, :ok, "")
          {:error, :malformed} -> send_resp(conn, :bad_request, "")
        end

      {:error, :not_configured} ->
        # Not an error of the sender: the secret just is not set here.
        send_resp(conn, :service_unavailable, "")

      {:error, reason} ->
        Logger.warning("[Mail] webhook rejected reason=#{reason}")
        send_resp(conn, :unauthorized, "")
    end
  end

  defp header(conn, name), do: conn |> get_req_header(name) |> List.first()
end
