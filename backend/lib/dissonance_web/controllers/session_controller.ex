defmodule DissonanceWeb.SessionController do
  @moduledoc """
  Settings › Sessions: where the account is signed in.

    GET    /api/me/sessions       [{id, kind, name, os, createdAt, lastSeenAt, current}]
    DELETE /api/me/sessions/:id   sign that one out (not the current one: that is log out)
    DELETE /api/me/sessions       sign out every other session -> {count}

  Signing a session out closes its websocket, as logging out does. No IP or place is shown.
  """
  use DissonanceWeb, :controller

  alias Dissonance.Accounts
  alias Dissonance.Accounts.UserAgent

  def index(conn, _params) do
    sessions =
      Accounts.list_sessions(conn.assigns.current_user, conn.assigns[:auth_token])
      |> Enum.map(fn %{session: s, current: current} ->
        device = UserAgent.describe(s.user_agent)

        %{
          id: s.id,
          kind: device.kind,
          name: device.name,
          os: device.os,
          createdAt: s.inserted_at,
          lastSeenAt: s.last_seen_at,
          current: current
        }
      end)

    json(conn, %{data: sessions})
  end

  def delete(conn, %{"id" => id}) do
    with {:ok, _} <- Ecto.UUID.cast(id),
         :ok <-
           Accounts.delete_user_session(conn.assigns.current_user, id, conn.assigns[:auth_token]) do
      send_resp(conn, :no_content, "")
    else
      {:error, :current} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "use log out for this device"})

      _ ->
        conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  def delete_others(conn, _params) do
    n = Accounts.delete_other_sessions(conn.assigns.current_user, conn.assigns.auth_token)
    json(conn, %{count: n})
  end
end
