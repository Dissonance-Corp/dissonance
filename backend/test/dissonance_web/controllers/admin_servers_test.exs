defmodule DissonanceWeb.AdminServersTest do
  @moduledoc """
  Platform admins: every permission in every server, above the owner, and entering
  servers hidden (not listed, not seen online, no welcome), each entry and exit logged.
  """
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, Profiles, PresenceVisibility, Servers}
  alias Dissonance.Servers.Permissions

  defp insert_user(name, attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(
      Map.merge(%{email: "adm_#{n}@example.com", google_sub: "adm_sub_#{n}", display_name: name}, attrs)
    )
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp actions(admin) do
    Repo.all(
      from l in Dissonance.Accounts.AdminLog,
        where: l.actor_id == ^admin.id,
        order_by: [asc: l.inserted_at],
        select: l.action
    )
  end

  setup do
    owner = insert_user("Dona")
    admin = insert_user("Staff", %{role: "admin"})
    {:ok, server} = Servers.create_server(owner, %{name: "Casa Azul"})
    {:ok, _} = Channels.create_channel(server, %{name: "jogatina-secreta", type: "text"})
    %{owner: owner, admin: admin, server: server}
  end

  describe "who may use it" do
    test "a regular member gets 403", %{conn: conn, owner: owner, server: server} do
      assert conn |> as(owner) |> get("/api/admin/servers") |> json_response(403)
      assert conn |> as(owner) |> post("/api/admin/servers/#{server.id}/enter") |> json_response(403)
    end
  end

  describe "searching" do
    test "finds servers by their name or by a channel's name", %{conn: conn, admin: admin, server: server} do
      for q <- ["azul", "secreta"] do
        [found] = conn |> as(admin) |> get("/api/admin/servers", q: q) |> json_response(200) |> Map.fetch!("data")
        assert found["id"] == server.id
        assert found["inside"] == nil
        assert found["memberCount"] == 1
        assert Enum.any?(found["channels"], &(&1["name"] == "jogatina-secreta"))
      end

      assert conn |> as(admin) |> get("/api/admin/servers", q: "nada-disso") |> json_response(200) == %{"data" => []}
    end
  end

  describe "entering hidden" do
    test "is not listed, posts no welcome, and is logged", %{conn: conn, admin: admin, owner: owner, server: server} do
      body = conn |> as(admin) |> post("/api/admin/servers/#{server.id}/enter") |> json_response(200)
      assert body["data"]["inside"] == "hidden"

      # The admin sees the server (flagged) and its detail...
      [listed] = conn |> as(admin) |> get("/api/servers") |> json_response(200) |> Map.fetch!("data")
      assert listed["hidden"] == true
      detail = conn |> as(admin) |> get("/api/servers/#{server.id}") |> json_response(200) |> Map.fetch!("data")

      # ...but nobody sees the admin among the members.
      member_ids = Enum.map(detail["members"], & &1["userId"])
      assert owner.id in member_ids
      refute admin.id in member_ids

      refute Repo.exists?(from m in Dissonance.Messaging.Message, where: m.kind == "welcome")
      assert actions(admin) == ["server.enter_hidden"]

      # The count stays the same in the search.
      [found] = conn |> as(admin) |> get("/api/admin/servers", q: "azul") |> json_response(200) |> Map.fetch!("data")
      assert found["inside"] == "hidden"
      assert found["memberCount"] == 1
    end

    test "others don't see the admin online nor through a mutual server", %{admin: admin, owner: owner, server: server} do
      {:ok, _} = Servers.enter_hidden(server, admin)

      assert to_string(owner.id) in PresenceVisibility.visible_ids(admin.id)
      refute to_string(admin.id) in PresenceVisibility.visible_ids(owner.id)

      assert {:error, :not_found} = Profiles.get_profile(owner, admin.id)
      assert {:ok, _} = Profiles.get_profile(admin, owner.id)
    end

    test "only platform admins can", %{owner: owner, server: server} do
      outsider = insert_user("Curioso")
      assert {:error, :forbidden} = Servers.enter_hidden(server, outsider)
      assert {:error, :forbidden} = Servers.enter_hidden(server, owner)
    end
  end

  describe "power inside" do
    test "every permission, and above the owner", %{admin: admin, owner: owner, server: server} do
      {:ok, admin_member} = Servers.enter_hidden(server, admin)
      owner_member = Servers.get_membership(server, owner)

      assert Servers.member_permissions(admin_member) == Permissions.all_permissions()
      assert Servers.top_role_position(admin_member) == -2

      # The admin can act on the owner; the owner can't act on the admin.
      assert :ok = Servers.require_can_moderate(owner_member, admin_member)
      assert {:error, :hierarchy} = Servers.require_can_moderate(admin_member, owner_member)
    end

    test "can delete the server, logged", %{conn: conn, admin: admin, server: server} do
      {:ok, _} = Servers.enter_hidden(server, admin)
      assert conn |> as(admin) |> delete("/api/servers/#{server.id}", confirm: "true") |> response(204)
      refute Servers.get_server(server.id)
      assert "server.delete" in actions(admin)
    end
  end

  describe "what the team does inside" do
    test "every change is recorded with the server and the person", %{conn: conn, admin: admin, server: server} do
      victim = insert_user("Bagunceiro")
      {:ok, _} = Servers.add_member(server, victim)
      {:ok, _} = Servers.enter_hidden(server, admin)

      assert conn |> as(admin) |> delete("/api/servers/#{server.id}/members/#{victim.id}") |> response(204)
      refute Servers.get_membership(server, victim)

      [log] =
        Repo.all(from l in Dissonance.Accounts.AdminLog, where: l.actor_id == ^admin.id and l.action == "team.member.kick")

      assert log.target_id == server.id
      assert log.metadata["name"] == "Casa Azul"
      assert log.metadata["target"] == "Bagunceiro"
    end

    test "reads and failed attempts are not recorded", %{conn: conn, admin: admin, server: server} do
      {:ok, _} = Servers.enter_hidden(server, admin)
      assert conn |> as(admin) |> get("/api/servers/#{server.id}/roles") |> json_response(200)
      # Kicking yourself fails: nothing to record.
      assert conn |> as(admin) |> delete("/api/servers/#{server.id}/members/#{admin.id}") |> json_response(422)
      assert actions(admin) == []
    end

    test "the owner and an admin in their own server are not the team", %{admin: admin, owner: owner, server: server} do
      refute Servers.team_actor?(Servers.get_membership(server, owner))
      {:ok, own} = Servers.create_server(admin, %{name: "Do Staff"})
      refute Servers.team_actor?(Servers.get_membership(own, admin))
      {:ok, hidden} = Servers.enter_hidden(server, admin)
      assert Servers.team_actor?(hidden)
    end
  end

  describe "leaving" do
    test "removes the hidden membership, logged; twice is a conflict", %{conn: conn, admin: admin, server: server} do
      {:ok, _} = Servers.enter_hidden(server, admin)

      assert conn |> as(admin) |> delete("/api/admin/servers/#{server.id}/enter") |> response(204)
      refute Servers.get_membership(server, admin)
      assert actions(admin) == ["server.leave_hidden"]

      assert conn |> as(admin) |> delete("/api/admin/servers/#{server.id}/enter") |> json_response(409)
    end

    test "leaving through the regular 'leave server' is logged too", %{conn: conn, admin: admin, server: server} do
      {:ok, _} = Servers.enter_hidden(server, admin)
      assert conn |> as(admin) |> delete("/api/servers/#{server.id}/members/me") |> response(204)
      refute Servers.get_membership(server, admin)
      assert actions(admin) == ["server.leave_hidden"]
    end
  end
end
