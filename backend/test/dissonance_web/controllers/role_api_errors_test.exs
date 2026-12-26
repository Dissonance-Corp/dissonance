defmodule DissonanceWeb.RoleApiErrorsTest do
  @moduledoc """
  How the roles API answers each refusal (`role_controller_test.exs` covers the happy path):
  hierarchy, the default role, a member or role of another server, a bad reorder.
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Servers.{Permissions, Role}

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
    admin = user("admin")
    plain = user("comum")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    Dissonance.RoleFixtures.add_suggested_roles(server)
    owner_m = Servers.get_membership(server, owner)
    {:ok, admin_m} = Servers.add_member(server, admin)
    {:ok, _} = Servers.add_member(server, plain)
    role = fn name -> Repo.get_by!(Role, server_id: server.id, name: name) end
    {:ok, _} = Servers.add_member_role(admin_m, role.("Admin"), owner_m)
    %{owner: owner, admin: admin, plain: plain, server: server, role: role}
  end

  test "giving a role at or above mine is role_hierarchy (403)", %{conn: conn, admin: admin, plain: plain, server: server, role: role} do
    assert %{"error" => "role_hierarchy"} =
             conn |> as(admin) |> put(~p"/api/servers/#{server.id}/members/#{plain.id}/roles/#{role.("Admin").id}") |> json_response(403)

    assert conn |> as(admin) |> put(~p"/api/servers/#{server.id}/members/#{plain.id}/roles/#{role.("Moderator").id}") |> response(204)
    assert conn |> as(admin) |> delete(~p"/api/servers/#{server.id}/members/#{plain.id}/roles/#{role.("Moderator").id}") |> response(204)
  end

  test "the default role is never given (422)", %{conn: conn, owner: owner, plain: plain, server: server, role: role} do
    assert %{"error" => "default_role"} =
             conn |> as(owner) |> put(~p"/api/servers/#{server.id}/members/#{plain.id}/roles/#{role.("Member").id}") |> json_response(422)
  end

  test "a member or a role of another server is not found", %{conn: conn, owner: owner, plain: plain, server: server, role: role} do
    {:ok, other} = Servers.create_server(owner, %{name: "Outra"})
    Dissonance.RoleFixtures.add_suggested_roles(other)
    foreign = Repo.get_by!(Role, server_id: other.id, name: "Moderator")
    stranger = user("estranho")

    assert conn |> as(owner) |> put(~p"/api/servers/#{server.id}/members/#{plain.id}/roles/#{foreign.id}") |> json_response(404)
    assert conn |> as(owner) |> put(~p"/api/servers/#{server.id}/members/#{stranger.id}/roles/#{role.("Moderator").id}") |> json_response(404)
    assert conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/roles/#{foreign.id}", %{name: "x"}) |> json_response(404)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/roles/#{Ecto.UUID.generate()}") |> json_response(404)
  end

  test "a plain member is refused (403)", %{conn: conn, plain: plain, server: server, role: role} do
    assert %{"error" => "insufficient permissions"} =
             conn |> as(plain) |> post(~p"/api/servers/#{server.id}/roles", %{name: "x"}) |> json_response(403)

    assert conn |> as(plain) |> put(~p"/api/servers/#{server.id}/members/#{plain.id}/roles/#{role.("Moderator").id}") |> json_response(403)
  end

  test "creating a role with a permission I lack is role_hierarchy", %{conn: conn, admin: admin, server: server} do
    assert %{"error" => "role_hierarchy"} =
             conn
             |> as(admin)
             |> post(~p"/api/servers/#{server.id}/roles", %{name: "Dono 2", permissions: Permissions.manage_server()})
             |> json_response(403)
  end

  test "reordering needs every role, and only mine below", %{conn: conn, owner: owner, admin: admin, server: server, role: role} do
    ids = Enum.map(["Admin", "Moderator"], &role.(&1).id)

    assert conn |> as(owner) |> put(~p"/api/servers/#{server.id}/roles/order", %{roleIds: Enum.take(ids, 1)}) |> json_response(422)
    assert conn |> as(admin) |> put(~p"/api/servers/#{server.id}/roles/order", %{roleIds: Enum.reverse(ids)}) |> json_response(403)
    assert %{"data" => _} = conn |> as(owner) |> put(~p"/api/servers/#{server.id}/roles/order", %{roleIds: ids}) |> json_response(200)
  end
end
