defmodule DissonanceWeb.TeamTwoFactorTest do
  @moduledoc """
  R9: the team's powers (owner, admin, staff) need two-factor sign-in. Without it the
  account works as a member; its rung still protects it from those below.
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.{PlatformRole, User}
  alias Dissonance.TeamFixtures

  # Without two-factor: `TeamFixtures.team_ready/1` turns it on.
  defp user(role \\ "member") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "tf_#{n}@example.com", google_sub: "tf_sub_#{n}", display_name: "T#{n}", role: role})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  test "without two-factor the panel is closed to every rung", %{conn: conn} do
    for role <- ["owner", "admin", "staff"] do
      someone = user(role)
      assert %{"error" => "forbidden"} = conn |> as(someone) |> get("/api/admin/users") |> json_response(403), role
      refute PlatformRole.admin_now?(someone)

      ready = TeamFixtures.two_factor_on(someone)
      assert conn |> as(ready) |> get("/api/admin/users") |> json_response(200), role
    end
  end

  test "an admin without two-factor has no power in servers", %{conn: conn} do
    admin = user("admin")
    {:ok, server} = Servers.create_server(user(), %{name: "Casa"})

    refute Servers.platform_admin?(admin.id)
    assert {:error, :forbidden} = Servers.enter_hidden(server, admin)
    assert conn |> as(admin) |> post("/api/admin/servers/#{server.id}/enter") |> json_response(403)

    admin = TeamFixtures.two_factor_on(admin)
    assert Servers.platform_admin?(admin.id)
    assert {:ok, %{hidden: true}} = Servers.enter_hidden(server, admin)
  end

  test "an owner without two-factor gives no roles, and acts on nobody", %{conn: conn} do
    owner = user("owner")
    member = user()

    assert PlatformRole.check_change(owner, member, "staff") == {:error, :forbidden}
    refute PlatformRole.can_act_on?(owner, member)

    assert conn |> as(owner) |> put("/api/admin/users/#{member.id}/role", %{role: "staff"}) |> json_response(403)
    assert Repo.get!(User, member.id).role == "member"
  end

  test "the rung still protects an account without two-factor", %{conn: conn} do
    staff = TeamFixtures.two_factor_on(user("staff"))
    admin = user("admin")

    assert %{"error" => "platform_hierarchy"} =
             conn |> as(staff) |> delete("/api/admin/users/#{admin.id}/access") |> json_response(403)
  end

  test "an admin whose two-factor is turned off leaves the servers they were in hidden", %{conn: conn} do
    owner = TeamFixtures.two_factor_on(user("owner"))
    admin = TeamFixtures.two_factor_on(user("admin"))
    {:ok, server} = Servers.create_server(user(), %{name: "Casa"})
    {:ok, %{hidden: true}} = Servers.enter_hidden(server, admin)

    assert conn |> as(owner) |> delete("/api/admin/users/#{admin.id}/2fa") |> json_response(200)
    assert Servers.get_membership(server, Repo.get!(User, admin.id)) == nil
  end
end
