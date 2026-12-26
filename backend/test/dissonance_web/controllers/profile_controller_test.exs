defmodule DissonanceWeb.ProfileControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "pc_#{n}@example.com",
      google_sub: "pc_sub_#{n}",
      display_name: "PC #{n}"
    })
    |> Repo.insert!()
  end

  defp authed(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  test "requires authentication", %{conn: conn} do
    assert conn |> get(~p"/api/users/#{Ecto.UUID.generate()}/profile") |> json_response(401)
    assert conn |> post(~p"/api/me/activity", %{game: "x"}) |> json_response(401)
  end

  test "GET /api/users/:id/profile returns a profile for server mates and 404 for strangers", %{conn: conn} do
    me = insert_user()
    mate = insert_user()
    stranger = insert_user()
    {:ok, server} = Servers.create_server(me, %{name: "Casa"})
    {:ok, _} = Servers.add_member(server, mate)

    body = conn |> authed(me) |> get(~p"/api/users/#{mate.id}/profile") |> json_response(200)
    assert body["data"]["id"] == mate.id
    assert [%{"name" => "Casa"}] = body["data"]["mutualServers"]

    assert conn |> authed(me) |> get(~p"/api/users/#{stranger.id}/profile") |> json_response(404)
  end

  test "POST /api/me/activity is ignored while the user has it off", %{conn: conn} do
    {:ok, user} = Accounts.update_user(insert_user(), %{show_game_activity: false})

    body = conn |> authed(user) |> post(~p"/api/me/activity", %{game: "Dota 2"}) |> json_response(200)
    assert body["data"]["recorded"] == false

    {:ok, _} = Accounts.update_user(user, %{show_game_activity: true})
    body = conn |> authed(user) |> post(~p"/api/me/activity", %{game: "Dota 2"}) |> json_response(200)
    assert body["data"]["recorded"] == true
  end

  test "POST /api/me/activity keeps the WoW character and a bad one does not break the heartbeat", %{conn: conn} do
    user = insert_user()
    {:ok, user} = Accounts.update_user(user, %{show_game_activity: true})

    character = %{
      name: "Assefalu",
      classFile: "MAGE",
      level: 10,
      zone: "Thousand Needles"
    }

    body =
      conn
      |> authed(user)
      |> post(~p"/api/me/activity", %{game: "World of Warcraft", character: character})
      |> json_response(200)

    assert body["data"]["recorded"] == true

    body =
      conn
      |> authed(user)
      |> post(~p"/api/me/activity", %{game: "World of Warcraft", character: %{classFile: "NOPE"}})
      |> json_response(200)

    assert body["data"]["recorded"] == true

    game = Repo.get_by!(Dissonance.Profiles.UserGame, user_id: user.id, name: "World of Warcraft")
    assert %{"name" => "Assefalu", "level" => 10, "classFile" => "MAGE"} = game.details
  end

  test "POST /api/me/activity rejects invalid payloads", %{conn: conn} do
    user = insert_user()
    {:ok, _} = Accounts.update_user(user, %{show_game_activity: true})

    assert conn |> authed(user) |> post(~p"/api/me/activity", %{}) |> json_response(422)
    assert conn |> authed(user) |> post(~p"/api/me/activity", %{game: "  "}) |> json_response(422)
    assert conn |> authed(user) |> post(~p"/api/me/activity", %{game: 123}) |> json_response(422)
  end

  test "DELETE /api/me/games clears the history", %{conn: conn} do
    user = insert_user()
    {:ok, user} = Accounts.update_user(user, %{show_game_activity: true})
    {:ok, _} = Dissonance.Profiles.record_activity(user, "Dota 2")

    body = conn |> authed(user) |> delete(~p"/api/me/games") |> json_response(200)
    assert body["data"]["removed"] == 1
  end

  test "PATCH /api/me updates bio, banner and the sharing switch", %{conn: conn} do
    user = insert_user()

    body =
      conn
      |> authed(user)
      |> patch(~p"/api/me", %{bio: "  Olá  ", bannerColor: "#eb459e", showGameActivity: true})
      |> json_response(200)

    assert body["data"]["bio"] == "Olá"
    assert body["data"]["bannerColor"] == "#eb459e"
    assert body["data"]["showGameActivity"] == true

    assert conn |> authed(user) |> patch(~p"/api/me", %{bannerColor: "javascript:alert(1)"}) |> json_response(422)

    me = conn |> authed(user) |> get(~p"/api/me") |> json_response(200)
    assert me["data"]["showGameActivity"] == true
  end
end
