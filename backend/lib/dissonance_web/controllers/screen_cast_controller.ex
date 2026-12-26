defmodule DissonanceWeb.ScreenCastController do
  @moduledoc """
  Cast of a call's shared screen to a TV (see `Dissonance.ScreenCast`).

    * `config` and `launch` are called by the signed-in web app.
    * `authorize` is called by the Cast Receiver, which has no session: it carries the launch token.
      Its origin (`CAST_RECEIVER_URL`) is allowed on `/api/screen-cast/receiver` only (see
      `DissonanceWeb.Endpoint.cors_origins/1` and `DissonanceWeb.OriginCheck`).
  """
  use DissonanceWeb, :controller

  alias Dissonance.ScreenCast

  # GET /api/screen-cast/config
  def config(conn, _params), do: json(conn, %{data: ScreenCast.public_config()})

  # POST /api/channels/:channel_id/screen-cast/launch  {sharer?}
  def launch(conn, %{"channel_id" => channel_id} = params) do
    case ScreenCast.launch(channel_id, conn.assigns.current_user, params["sharer"]) do
      {:ok, grant} -> json(conn, %{data: grant})
      {:error, :cast_disabled} -> conn |> put_status(:service_unavailable) |> json(%{error: "Cast is not available"})
      {:error, _} -> conn |> put_status(:forbidden) |> json(%{error: "You cannot cast this call"})
    end
  end

  # POST /api/screen-cast/receiver/authorize  {launch_token}
  def authorize(conn, %{"launch_token" => token}) do
    case ScreenCast.authorize(token) do
      {:ok, grant} -> json(conn, grant)
      {:error, _} -> conn |> put_status(:unauthorized) |> json(%{error: "invalid_launch"})
    end
  end

  def authorize(conn, _params), do: conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})
end
