defmodule DissonanceWeb.EveryoneModerationTest do
  @moduledoc "R8: the default role (@everyone) never carries moderation permissions."
  use DissonanceWeb.ConnCase, async: true

  import Bitwise

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Servers.Permissions

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    owner = user("dono")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    %{owner: owner, server: server, everyone: Servers.get_default_role(server)}
  end

  test "each moderation permission is refused on @everyone", %{conn: conn, owner: owner, server: server, everyone: everyone} do
    for bit <- [Permissions.manage_members(), Permissions.delete_messages(), Permissions.mute_members(), Permissions.move_members()] do
      assert %{"error" => "everyone_moderation"} =
               conn
               |> as(owner)
               |> patch(~p"/api/servers/#{server.id}/roles/#{everyone.id}", %{permissions: everyone.permissions ||| bit})
               |> json_response(422)
    end

    assert Servers.get_default_role(server).permissions == everyone.permissions
  end

  test "the rest of @everyone's permissions still change", %{conn: conn, owner: owner, server: server, everyone: everyone} do
    perms = Permissions.default_permissions() ||| Permissions.video() ||| Permissions.manage_invites()

    assert %{"data" => %{"permissions" => ^perms}} =
             conn
             |> as(owner)
             |> patch(~p"/api/servers/#{server.id}/roles/#{everyone.id}", %{permissions: perms})
             |> json_response(200)
  end

  test "other roles can still have them", %{owner: owner, server: server} do
    owner_m = Servers.get_membership(server, owner)

    assert {:ok, _} =
             Servers.create_role(server, owner_m, %{"name" => "Mods", "permissions" => Permissions.moderation_permissions()})
  end
end
