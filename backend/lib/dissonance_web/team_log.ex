defmodule DissonanceWeb.TeamLog do
  @moduledoc """
  The admin log for what the Dissonance team does inside servers: platform admins acting in
  a server they don't own (`Dissonance.Servers.team_actor?/1`). The people in the server see
  "Equipe Dissonance"; the admin log keeps who it was.

  REST changes are recorded by `DissonanceWeb.ServerMemberPlug`, so every route under a
  server is covered, including ones added later. The chat socket records its own actions
  (deleting and pinning messages) with `record/5`.

  The action is "team.<area>.<action>", e.g. "team.member.kick" or "team.role.update"; the
  metadata names the server and, when there is one, the person the action was about.
  """

  alias Dissonance.{Accounts, Repo}
  alias Dissonance.Accounts.User

  # Recorded by their own routes (server.delete, server.leave_hidden) or not a change to
  # the server (playing a sound in a call).
  @skip [
    {DissonanceWeb.ServerController, :delete},
    {DissonanceWeb.ServerController, :leave},
    {DissonanceWeb.SoundController, :play}
  ]

  @doc "Records a request that succeeded. Called by `ServerMemberPlug` just before the response goes out."
  def record_conn(conn, server) do
    controller = Phoenix.Controller.controller_module(conn)
    action = Phoenix.Controller.action_name(conn)

    if {controller, action} not in @skip do
      record(
        conn.assigns.current_user,
        "team.#{area(controller)}.#{action}",
        server,
        conn.params["user_id"],
        %{ip: DissonanceWeb.ClientIP.get(conn)}
      )
    end

    :ok
  end

  @doc "Records `action` (\"team.…\") by `actor` in `server`, about the user `target_id` (or nil)."
  def record(%User{} = actor, action, server, target_id, extra \\ %{}) do
    metadata =
      %{name: server.name}
      |> put_target(target_id)
      |> Map.merge(extra)

    Accounts.log_admin_action(actor, action, "server", server.id, metadata)
  end

  defp put_target(metadata, nil), do: metadata

  defp put_target(metadata, target_id) do
    with {:ok, id} <- Ecto.UUID.cast(target_id),
         %User{} = user <- Repo.get(User, id) do
      Map.merge(metadata, %{target: user.display_name || user.username, target_id: user.id})
    else
      _ -> metadata
    end
  end

  # DissonanceWeb.MemberController -> "member"
  defp area(controller) do
    controller
    |> Module.split()
    |> List.last()
    |> String.replace_suffix("Controller", "")
    |> Macro.underscore()
  end
end
