defmodule DissonanceWeb.SuspensionTest do
  @moduledoc """
  Suspending an account (R3): it can't sign in, its sessions end now and it can be undone.
  Same ladder as the roles (Accounts.PlatformRole): only accounts strictly below.
  """
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{AdminLog, User}

  @password "correct horse battery"

  defp user(role \\ "member") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "su_#{n}@example.com", google_sub: "su_sub_#{n}", display_name: "S#{n}", role: role})
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  # An account with a username and password, to sign in with.
  defp password_user do
    name = "susp#{System.unique_integer([:positive])}"
    %User{} |> User.registration_changeset(%{"username" => name, "password" => @password}) |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp login(user, password \\ @password), do: post(build_conn(), "/auth/password/login", %{username: user.username, password: password})

  defp suspend(conn, actor, target), do: conn |> as(actor) |> post("/api/admin/users/#{target.id}/suspend")
  defp unsuspend(conn, actor, target), do: conn |> as(actor) |> delete("/api/admin/users/#{target.id}/suspend")

  test "a suspended account loses its sessions and can't sign in until it's lifted", %{conn: conn} do
    admin = user("admin")
    target = password_user()
    {:ok, {token, _}} = Accounts.create_session(target)

    assert %{"data" => %{"suspendedAt" => at}} = conn |> suspend(admin, target) |> json_response(200)
    assert is_binary(at)
    assert Accounts.get_user_by_session_token(token) == {:error, :invalid}
    assert Accounts.create_session(Repo.get!(User, target.id)) == {:error, :suspended}

    assert %{"error" => "account suspended"} = target |> login() |> json_response(403)
    # A wrong password says nothing about the suspension.
    assert %{"error" => "wrong username or password"} = target |> login("wrong wrong wrong") |> json_response(401)

    assert %{"data" => %{"suspendedAt" => nil}} = conn |> unsuspend(admin, target) |> json_response(200)
    assert %{"token" => _} = target |> login() |> json_response(200)
  end

  test "the panel lists who is suspended and the log records both steps", %{conn: conn} do
    admin = user("admin")
    target = user()
    conn |> suspend(admin, target) |> json_response(200)
    conn |> suspend(admin, target) |> json_response(200)
    conn |> unsuspend(admin, target) |> json_response(200)
    conn |> suspend(admin, target) |> json_response(200)

    listed = conn |> as(admin) |> get("/api/admin/users") |> json_response(200) |> Map.fetch!("data") |> Enum.find(&(&1["id"] == target.id))
    assert is_binary(listed["suspendedAt"])

    actions = Repo.all(from l in AdminLog, where: l.actor_id == ^admin.id, order_by: [asc: l.inserted_at, asc: l.id], select: l.action)
    assert actions == ["user.suspend", "user.unsuspend", "user.suspend"]
  end

  test "only accounts below: staff suspend members, nobody suspends their own rung", %{conn: conn} do
    owner = user("owner")
    admin = user("admin")
    staff = user("staff")

    assert conn |> suspend(staff, user()) |> json_response(200)
    assert %{"error" => "platform_hierarchy"} = conn |> suspend(staff, user("staff")) |> json_response(403)
    assert %{"error" => "platform_hierarchy"} = conn |> suspend(admin, user("admin")) |> json_response(403)
    assert %{"error" => "platform_hierarchy"} = conn |> suspend(admin, owner) |> json_response(403)
    assert %{"error" => "platform_hierarchy"} = conn |> suspend(owner, user("owner")) |> json_response(403)
    assert %{"error" => "platform_self"} = conn |> suspend(admin, admin) |> json_response(403)
    assert conn |> suspend(owner, admin) |> json_response(200)
    assert conn |> as(user()) |> post("/api/admin/users/#{staff.id}/suspend") |> json_response(403)
  end

  test "an unknown account is a 404", %{conn: conn} do
    admin = user("admin")
    assert conn |> as(admin) |> post("/api/admin/users/#{Ecto.UUID.generate()}/suspend") |> json_response(404)
    assert conn |> as(admin) |> post("/api/admin/users/nope/suspend") |> json_response(404)
  end
end
