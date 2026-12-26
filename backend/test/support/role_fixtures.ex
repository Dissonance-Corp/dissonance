defmodule Dissonance.RoleFixtures do
  @moduledoc """
  The Admin and Moderator roles servers used to be created with. New servers only get
  @everyone now (R7): the roles screen suggests these two, so tests that need a ladder of
  roles add them here, with the permissions the clients suggest.
  """

  import Bitwise

  alias Dissonance.Repo
  alias Dissonance.Servers.{Permissions, Role, Server}

  def admin_permissions, do: Permissions.all_permissions() - Permissions.manage_server()

  def moderator_permissions do
    Permissions.delete_messages() ||| Permissions.manage_invites() ||| Permissions.send_messages() |||
      Permissions.attach_files() ||| Permissions.connect_voice() ||| Permissions.speak_voice() |||
      Permissions.mute_members() ||| Permissions.move_members()
  end

  @doc "Adds Admin (top) and Moderator below it to a server that has no other role yet."
  def add_suggested_roles(%Server{id: server_id}) do
    for {name, permissions, position} <- [{"Admin", admin_permissions(), 0}, {"Moderator", moderator_permissions(), 1}] do
      %Role{}
      |> Role.changeset(%{
        server_id: server_id,
        name: name,
        permissions: permissions,
        position: position,
        is_default: false,
        hoist: true
      })
      |> Repo.insert!()
    end
  end
end
