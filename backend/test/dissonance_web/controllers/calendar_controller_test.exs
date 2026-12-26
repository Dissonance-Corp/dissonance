defmodule DissonanceWeb.CalendarControllerTest do
  @moduledoc "Events made in the calendar, over the API: create, who can be invited, answer an invite."
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.User

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "cc_#{n}@example.com",
      google_sub: "cc_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp tomorrow,
    do: DateTime.utc_now() |> DateTime.add(24 * 3600, :second) |> DateTime.to_iso8601()

  setup do
    ana = user("Ana")
    bruno = user("Bruno")
    {:ok, server} = Servers.create_server(ana, %{name: "Gaming Night"})
    {:ok, _} = Servers.add_member(server, bruno)
    %{ana: ana, bruno: bruno, server: server}
  end

  test "Ana makes an event and invites Bruno, who accepts it", %{
    conn: conn,
    ana: ana,
    bruno: bruno
  } do
    people = conn |> as(ana) |> get(~p"/api/calendar/people?q=bru") |> json_response(200)
    assert [%{"id" => id, "displayName" => "Bruno", "friend" => false}] = people["people"]
    assert id == bruno.id

    body = %{
      title: "Jogatina",
      startsAt: tomorrow(),
      description: "Na sala",
      invitees: [bruno.id]
    }

    created = conn |> as(ana) |> post(~p"/api/calendar", body) |> json_response(201)
    event = created["event"]
    assert event["kind"] == "own" and event["title"] == "Jogatina"
    assert Enum.find(event["attendees"], &(&1["id"] == bruno.id))["pending"]

    [invite] = (conn |> as(bruno) |> get(~p"/api/calendar") |> json_response(200))["events"]
    assert invite["id"] == event["id"]

    accepted =
      conn |> as(bruno) |> post(~p"/api/calendar/#{event["id"]}/accept") |> json_response(200)

    refute Enum.find(accepted["event"]["attendees"], &(&1["id"] == bruno.id))["pending"]

    assert conn
           |> as(bruno)
           |> post(~p"/api/calendar/#{event["id"]}/accept")
           |> json_response(409)
  end

  test "says what is wrong with an event", %{conn: conn, ana: ana} do
    stranger = user("Estranho")
    no_title = conn |> as(ana) |> post(~p"/api/calendar", %{title: "", startsAt: tomorrow()})
    assert %{"error" => "invalid", "field" => "title"} = json_response(no_title, 422)

    body = %{title: "Raid", startsAt: tomorrow(), invitees: [stranger.id]}

    assert %{"error" => "not_invitable"} =
             conn |> as(ana) |> post(~p"/api/calendar", body) |> json_response(422)
  end

  test "Ana invites her whole server; Bruno sees it and accepts", %{
    conn: conn,
    ana: ana,
    bruno: bruno,
    server: server
  } do
    servers = conn |> as(ana) |> get(~p"/api/calendar/servers") |> json_response(200)
    assert [%{"id" => id, "name" => "Gaming Night", "members" => 2}] = servers["servers"]
    assert id == server.id

    assert conn |> as(bruno) |> get(~p"/api/calendar/servers") |> json_response(200) == %{
             "servers" => []
           }

    body = %{title: "Raid", startsAt: tomorrow(), server: server.id}
    event = (conn |> as(ana) |> post(~p"/api/calendar", body) |> json_response(201))["event"]
    assert event["invitedServer"]["name"] == "Gaming Night"

    [invite] = (conn |> as(bruno) |> get(~p"/api/calendar") |> json_response(200))["events"]
    assert invite["id"] == event["id"]

    accepted =
      conn |> as(bruno) |> post(~p"/api/calendar/#{event["id"]}/accept") |> json_response(200)

    assert Enum.find(accepted["event"]["attendees"], &(&1["id"] == bruno.id))["pending"] == false

    # Bruno can't manage it, so he can't invite it whole.
    refused = conn |> as(bruno) |> post(~p"/api/calendar", body) |> json_response(422)
    assert refused["error"] == "not_invitable"
  end
end
