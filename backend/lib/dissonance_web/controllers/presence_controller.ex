defmodule DissonanceWeb.PresenceController do
  @moduledoc """
  Controller for querying online presence. Same rule as the presence channel: only users
  the caller may see (`Dissonance.PresenceVisibility`).
  """

  use DissonanceWeb, :controller
  alias Dissonance.PresenceVisibility
  alias DissonanceWeb.Presence

  # GET /api/presence
  def index(conn, _params) do
    visible = PresenceVisibility.visible_ids(conn.assigns.current_user.id)
    users = Map.take(Presence.list_online_users(), MapSet.to_list(visible))
    json(conn, %{data: users})
  end

  # GET /api/users/:id/presence
  def show(conn, %{"id" => user_id}) do
    info =
      if PresenceVisibility.visible?(conn.assigns.current_user.id, user_id),
        do: Presence.get_user_presence(user_id),
        else: %{userId: user_id, online: false, status: "offline"}

    json(conn, %{data: info})
  end
end
