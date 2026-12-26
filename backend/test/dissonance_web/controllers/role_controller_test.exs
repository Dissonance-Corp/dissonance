defmodule DissonanceWeb.RoleControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, Role}

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "rolectl_#{n}@example.com", google_sub: "rolectl_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    owner = insert_user("Dono")
    member = insert_user("Membro")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    Dissonance.RoleFixtures.add_suggested_roles(server)
    {:ok, _} = Servers.add_member(server, member)
    %{owner: owner, member: member, server: server}
  end

  test "lists roles top to bottom with member counts, @everyone last", %{conn: conn, owner: owner, server: server} do
    roles = conn |> as(owner) |> get(~p"/api/servers/#{server.id}/roles") |> json_response(200)

    assert Enum.map(roles["data"], & &1["name"]) == ["Admin", "Moderator", "Member"]
    assert %{"name" => "Admin", "memberCount" => 0} = hd(roles["data"])
    assert %{"isDefault" => true, "memberCount" => 2} = List.last(roles["data"])
  end

  test "a platform admin inside hidden is in no count", %{conn: conn, owner: owner, server: server} do
    admin = insert_user("Equipe")
    hidden = Repo.insert!(%Dissonance.Servers.ServerMember{
        server_id: server.id,
        user_id: admin.id,
        hidden: true,
        joined_at: DateTime.utc_now(:second)
      })
    role = Repo.get_by!(Role, server_id: server.id, name: "Admin")
    Repo.insert!(%Dissonance.Servers.MemberRole{member_id: hidden.id, role_id: role.id})

    roles = conn |> as(owner) |> get(~p"/api/servers/#{server.id}/roles") |> json_response(200)
    assert %{"name" => "Admin", "memberCount" => 0} = hd(roles["data"])
    assert %{"isDefault" => true, "memberCount" => 2} = List.last(roles["data"])
  end

  test "a new server starts with @everyone only", %{conn: conn, owner: owner} do
    {:ok, server} = Servers.create_server(owner, %{name: "Nova"})
    roles = conn |> as(owner) |> get(~p"/api/servers/#{server.id}/roles") |> json_response(200)

    assert [%{"name" => "Member", "isDefault" => true, "memberCount" => 1}] = roles["data"]
  end

  test "the owner creates, edits and deletes a role", %{conn: conn, owner: owner, server: server} do
    conn = as(conn, owner)

    %{"data" => %{"id" => id, "name" => "Musico"}} =
      conn |> post(~p"/api/servers/#{server.id}/roles", %{name: "Musico"}) |> json_response(201)

    assert %{"data" => %{"color" => "#E67E22", "hoist" => true}} =
             conn
             |> patch(~p"/api/servers/#{server.id}/roles/#{id}", %{color: "#E67E22", hoist: true})
             |> json_response(200)

    assert conn |> delete(~p"/api/servers/#{server.id}/roles/#{id}") |> response(204)
  end

  test "gives and takes a role from a member; the server detail lists it", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server
  } do
    conn = as(conn, owner)
    mod = Repo.get_by!(Role, server_id: server.id, name: "Moderator")

    assert conn |> put(~p"/api/servers/#{server.id}/members/#{member.id}/roles/#{mod.id}") |> response(204)

    detail = conn |> get(~p"/api/servers/#{server.id}") |> json_response(200)
    entry = Enum.find(detail["data"]["members"], &(&1["userId"] == member.id))
    assert entry["roleIds"] == [mod.id]
    assert entry["role"]["name"] == "Moderator"
    # Used by the members table in the settings.
    assert is_binary(entry["joinedAt"])
    assert is_binary(entry["accountCreatedAt"])
    assert Map.has_key?(entry, "username")

    assert conn |> delete(~p"/api/servers/#{server.id}/members/#{member.id}/roles/#{mod.id}") |> response(204)
  end

  test "members without manage roles are refused", %{conn: conn, member: member, server: server} do
    conn = as(conn, member)
    mod = Repo.get_by!(Role, server_id: server.id, name: "Moderator")

    assert %{"error" => "insufficient permissions"} =
             conn |> post(~p"/api/servers/#{server.id}/roles", %{name: "X"}) |> json_response(403)

    assert conn
           |> patch(~p"/api/servers/#{server.id}/roles/#{mod.id}", %{permissions: Permissions.all_permissions()})
           |> json_response(403)
  end

  test "the default role cannot be deleted", %{conn: conn, owner: owner, server: server} do
    default = Servers.get_default_role(server)

    assert %{"error" => "default_role"} =
             conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/roles/#{default.id}") |> json_response(422)
  end
end
