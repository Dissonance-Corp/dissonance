defmodule DissonanceWeb.PlatformRolesTest do
  @moduledoc """
  The platform ladder (Accounts.PlatformRole): owner > admin > staff > member. An account
  acts only on accounts below it and only gives roles below its own; owners are all equal
  and nobody becomes one through the app. Staff see the panel without power inside servers.
  """
  # Not async: some cases set FIRST_ADMIN_EMAIL and count the owners.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{PlatformRole, User}
  alias Dissonance.Servers

  defp user(role \\ "member") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "pr_#{n}@example.com", google_sub: "pr_sub_#{n}", display_name: "P#{n}", role: role})
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp set_role(conn, actor, target, role) do
    conn |> as(actor) |> put("/api/admin/users/#{target.id}/role", %{role: role})
  end

  defp role_of(user), do: Repo.get!(User, user.id).role

  # A team role goes only to an account with two-factor on.
  defp ready(user), do: Dissonance.TeamFixtures.two_factor_on(user)

  describe "the ladder" do
    test "who may give which role to whom" do
      owner = user("owner")
      admin = user("admin")
      other_admin = user("admin")
      staff = user("staff")
      member = user()

      assert PlatformRole.check_change(owner, member, "admin") == :ok
      assert PlatformRole.check_change(owner, admin, "member") == :ok
      assert PlatformRole.check_change(owner, admin, "owner") == {:error, :hierarchy}
      assert PlatformRole.check_change(owner, member, "owner") == {:error, :hierarchy}
      assert PlatformRole.check_change(owner, user("owner"), "admin") == {:error, :hierarchy}
      assert PlatformRole.check_change(owner, owner, "admin") == {:error, :self}

      assert PlatformRole.check_change(admin, member, "staff") == :ok
      assert PlatformRole.check_change(admin, staff, "member") == :ok
      assert PlatformRole.check_change(admin, member, "admin") == {:error, :hierarchy}
      assert PlatformRole.check_change(admin, other_admin, "member") == {:error, :hierarchy}
      assert PlatformRole.check_change(admin, owner, "member") == {:error, :hierarchy}

      assert PlatformRole.check_change(staff, member, "member") == {:error, :forbidden}
      assert PlatformRole.check_change(admin, member, "king") == {:error, :invalid_role}

      assert PlatformRole.can_act_on?(staff, member)
      refute PlatformRole.can_act_on?(staff, user("staff"))
      refute PlatformRole.can_act_on?(admin, other_admin)
      refute PlatformRole.can_act_on?(admin, admin)
      refute PlatformRole.can_act_on?(member, user())
    end

    test "owners are all equal: none acts on another" do
      owner = user("owner")
      other = user("owner")
      refute PlatformRole.can_act_on?(owner, other)
      assert PlatformRole.can_act_on?(owner, user("admin"))
    end
  end

  describe "PUT /api/admin/users/:id/role" do
    test "the owner gives and takes Admin", %{conn: conn} do
      owner = user("owner")
      member = ready(user())

      assert %{"data" => %{"role" => "admin"}} = conn |> set_role(owner, member, "admin") |> json_response(200)
      assert %{"data" => %{"role" => "member"}} = conn |> set_role(owner, member, "member") |> json_response(200)
      assert role_of(member) == "member"
    end

    test "an admin gives and takes Staff, but never Admin and never on another admin", %{conn: conn} do
      admin = user("admin")
      other = user("admin")
      member = ready(user())

      assert %{"data" => %{"role" => "staff"}} = conn |> set_role(admin, member, "staff") |> json_response(200)
      assert %{"error" => "platform_hierarchy"} = conn |> set_role(admin, member, "admin") |> json_response(403)
      assert %{"error" => "platform_hierarchy"} = conn |> set_role(admin, other, "member") |> json_response(403)
      assert role_of(other) == "admin"
    end

    test "a team role goes only to an account with two-factor on", %{conn: conn} do
      owner = user("owner")
      admin = user("admin")
      member = user()

      for {actor, role} <- [{owner, "admin"}, {owner, "staff"}, {admin, "staff"}] do
        assert %{"error" => "platform_two_factor"} =
                 build_conn() |> set_role(actor, member, role) |> json_response(422)
      end

      assert role_of(member) == "member"
      ready(member)
      assert %{"data" => %{"role" => "staff"}} = conn |> set_role(admin, member, "staff") |> json_response(200)
    end

    test "nobody touches the owner or their own role", %{conn: conn} do
      owner = user("owner")
      admin = user("admin")

      assert %{"error" => "platform_hierarchy"} = conn |> set_role(admin, owner, "member") |> json_response(403)
      assert %{"error" => "platform_self"} = conn |> set_role(owner, owner, "admin") |> json_response(422)
      assert %{"error" => "platform_self"} = conn |> set_role(admin, admin, "member") |> json_response(422)
      assert role_of(owner) == "owner"
    end

    test "nobody becomes an owner through the app, and owners don't touch each other", %{conn: conn} do
      owner = user("owner")
      other = user("owner")
      admin = user("admin")

      assert %{"error" => "platform_hierarchy"} = conn |> set_role(owner, admin, "owner") |> json_response(403)
      assert %{"error" => "platform_hierarchy"} = conn |> set_role(owner, other, "admin") |> json_response(403)
      assert %{"error" => "platform_hierarchy"} = conn |> as(owner) |> delete("/api/admin/users/#{other.id}/access") |> json_response(403)
      assert role_of(admin) == "admin"
      assert role_of(other) == "owner"
    end

    test "staff and members can't change roles", %{conn: conn} do
      staff = user("staff")
      member = user()

      assert conn |> set_role(staff, member, "member") |> json_response(403)
      assert conn |> set_role(member, user(), "staff") |> json_response(403)
    end

    test "an unknown role or account is refused", %{conn: conn} do
      owner = user("owner")
      assert %{"error" => "invalid role"} = conn |> set_role(owner, user(), "king") |> json_response(422)
      assert conn |> as(owner) |> put("/api/admin/users/#{Ecto.UUID.generate()}/role", %{role: "staff"}) |> json_response(404)
    end

    test "the old promote route gives Admin, only for the owner", %{conn: conn} do
      owner = user("owner")
      admin = user("admin")
      member = ready(user())

      assert conn |> as(admin) |> post("/api/admin/users/#{member.id}/promote") |> json_response(403)
      assert %{"data" => %{"role" => "admin"}} = conn |> as(owner) |> post("/api/admin/users/#{member.id}/promote") |> json_response(200)
    end

    test "an admin taken off the team leaves the servers they were in hidden", %{conn: conn} do
      owner = user("owner")
      admin = user("admin")
      {:ok, server} = Servers.create_server(user(), %{name: "Casa"})
      {:ok, %{hidden: true}} = Servers.enter_hidden(server, admin)

      conn |> set_role(owner, admin, "staff") |> json_response(200)
      assert Servers.get_membership(server, Repo.get!(User, admin.id)) == nil
    end
  end

  describe "staff" do
    test "see statistics, users, servers and reports, nothing else", %{conn: conn} do
      staff = user("staff")
      {:ok, server} = Servers.create_server(user(), %{name: "Casa"})

      for path <- ["/api/admin/analytics", "/api/admin/users", "/api/admin/servers", "/api/admin/reports"] do
        assert conn |> as(staff) |> get(path) |> json_response(200), path
      end

      for path <- ["/api/admin/logs", "/api/admin/account-invites", "/api/admin/allowed-emails"] do
        assert %{"error" => "forbidden"} = conn |> as(staff) |> get(path) |> json_response(403)
      end

      assert conn |> as(staff) |> post("/api/admin/servers/#{server.id}/enter") |> json_response(403)
      refute Servers.platform_admin?(staff.id)
    end

    test "disconnect members only", %{conn: conn} do
      staff = user("staff")

      assert conn |> as(staff) |> delete("/api/admin/users/#{user().id}/access") |> response(204)
      assert %{"error" => "platform_hierarchy"} = conn |> as(staff) |> delete("/api/admin/users/#{user("staff").id}/access") |> json_response(403)
      assert %{"error" => "platform_hierarchy"} = conn |> as(staff) |> delete("/api/admin/users/#{user("admin").id}/access") |> json_response(403)
      assert %{"error" => "platform_self"} = conn |> as(staff) |> delete("/api/admin/users/#{staff.id}/access") |> json_response(403)
    end
  end

  describe "inside a server" do
    test "the platform owner ranks above admins" do
      owner = user("owner")
      admin = user("admin")
      {:ok, server} = Servers.create_server(user(), %{name: "Casa"})
      {:ok, owner_member} = Servers.enter_hidden(server, owner)
      {:ok, admin_member} = Servers.enter_hidden(server, admin)

      assert Servers.top_role_position(owner_member) == -3
      assert Servers.top_role_position(admin_member) == -2
      assert Servers.require_can_moderate(owner_member, admin_member) == {:error, :hierarchy}
      assert Servers.require_can_moderate(admin_member, owner_member) == :ok
    end
  end

  describe "the owner at startup" do
    setup do
      previous = System.get_env("FIRST_ADMIN_EMAIL")
      System.delete_env("FIRST_ADMIN_EMAIL")
      on_exit(fn -> if previous, do: System.put_env("FIRST_ADMIN_EMAIL", previous), else: System.delete_env("FIRST_ADMIN_EMAIL") end)
    end

    test "without FIRST_ADMIN_EMAIL the oldest admin becomes the owner" do
      oldest = user("admin")
      _newer = user("admin")
      Repo.update_all(from(u in User, where: u.id == ^oldest.id), set: [inserted_at: ~N[2020-01-01 00:00:00]])

      assert Accounts.seed_first_admin() == :promoted
      assert role_of(oldest) == "owner"
      assert Accounts.seed_first_admin() == :already_owner
    end

    test "FIRST_ADMIN_EMAIL names the owner while there is none" do
      someone = user()
      System.put_env("FIRST_ADMIN_EMAIL", String.upcase(someone.email))

      assert Accounts.seed_first_admin() == :promoted
      assert role_of(someone) == "owner"
    end

    test "with owners already there, FIRST_ADMIN_EMAIL changes nothing" do
      first = user("admin")
      user("owner")
      System.put_env("FIRST_ADMIN_EMAIL", first.email)

      assert Accounts.seed_first_admin() == :already_owner
      assert role_of(first) == "admin"
    end
  end
end
