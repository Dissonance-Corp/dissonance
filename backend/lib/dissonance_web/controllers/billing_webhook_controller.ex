defmodule DissonanceWeb.BillingWebhookController do
  @moduledoc """
  POST /api/webhooks/abacatepay -- the payment provider's events (docs/hosting-plans.md,
  section 7).

  Public (the provider has no session): the request is checked first, and one that fails
  is rejected without being looked at. An accepted event is only recorded here; what it
  means is read at the provider afterwards (`Dissonance.Billing.Webhooks`).

  The provider takes any 2xx as delivered, and does not send again after a 400, 401 or 404.
  """
  use DissonanceWeb, :controller

  require Logger

  alias Dissonance.Billing
  alias Dissonance.Billing.Webhooks

  def create(conn, params) do
    if Billing.selling?() do
      conn = Plug.Conn.fetch_query_params(conn)
      request = %{headers: Map.new(conn.req_headers), query: conn.query_params}

      case Webhooks.receive(conn.assigns[:raw_body] || "", params, request) do
        {:ok, :recorded} ->
          Webhooks.Worker.nudge()
          send_resp(conn, :ok, "")

        # Sent again by the provider: already here.
        {:ok, :duplicate} ->
          send_resp(conn, :ok, "")

        # Not an error of the sender: the secret just is not set here.
        {:error, :not_configured} ->
          send_resp(conn, :not_found, "")

        {:error, :unauthorized} ->
          Logger.warning("[Billing] webhook rejected: not the provider's")
          send_resp(conn, :unauthorized, "")

        {:error, :malformed} ->
          send_resp(conn, :bad_request, "")
      end
    else
      # Nothing is sold on this instance.
      send_resp(conn, :not_found, "")
    end
  end
end
