defmodule DissonanceWeb.ServerMemberPlug do
  @moduledoc """
  Loads the server from the `:server_id` path param and verifies the
  current user is a member. Sets `conn.assigns.server` and
  `conn.assigns.membership`.

  Must be used after `AuthPlug` + `RequireAuthPlug`.
  """

  import Plug.Conn
  import Phoenix.Controller, only: [json: 2]

  alias Dissonance.Servers

  @behaviour Plug

  @impl Plug
  def init(opts), do: opts

  @impl Plug
  def call(%{params: %{"server_id" => server_id}} = conn, _opts) do
    user = conn.assigns.current_user

    case Servers.get_server(server_id) do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "server not found"}) |> halt()

      server ->
        case Servers.get_membership(server, user) do
          nil ->
            conn |> put_status(:forbidden) |> json(%{error: "not a member"}) |> halt()

          membership ->
            conn
            |> assign(:server, server)
            |> assign(:membership, membership)
            |> record_team_changes(server, membership)
        end
    end
  end

  def call(conn, _opts), do: conn

  # The Dissonance team acting in a server they don't own: every change that succeeds goes
  # to the admin log (DissonanceWeb.TeamLog). Reads aren't recorded.
  defp record_team_changes(%{method: method} = conn, _server, _membership) when method in ["GET", "HEAD"],
    do: conn

  defp record_team_changes(conn, server, membership) do
    if Servers.team_actor?(membership) do
      register_before_send(conn, fn conn ->
        if conn.status in 200..299, do: DissonanceWeb.TeamLog.record_conn(conn, server)
        conn
      end)
    else
      conn
    end
  end
end
