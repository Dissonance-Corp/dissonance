defmodule DissonanceWeb.SoundControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "soundctl_#{n}@example.com", google_sub: "soundctl_sub_#{n}", display_name: name})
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
    {:ok, _} = Servers.add_member(server, member)
    %{owner: owner, member: member, server: server}
  end

  defp add_sound(conn, user, server, attrs \\ %{}) do
    conn
    |> as(user)
    |> post(~p"/api/servers/#{server.id}/sounds", Map.merge(%{name: "garras", emoji: "🦅", url: "/uploads/abc.mp3"}, attrs))
  end

  test "the owner adds a sound, a member plays it and sees the counts", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server
  } do
    %{"data" => %{"id" => id, "name" => "garras", "volume" => 1.0}} = conn |> add_sound(owner, server) |> json_response(201)

    assert conn |> as(member) |> post(~p"/api/servers/#{server.id}/sounds/#{id}/play") |> response(204)

    assert %{"data" => [%{"id" => ^id, "plays" => 1, "myPlays" => 1}], "limit" => 100} =
             conn |> as(member) |> get(~p"/api/servers/#{server.id}/sounds") |> json_response(200)
  end

  test "a server holds up to 100 sounds", %{conn: conn, owner: owner, server: server} do
    now = NaiveDateTime.utc_now() |> NaiveDateTime.truncate(:second)

    sounds =
      for i <- 1..99 do
        %{
          name: "som #{i}",
          url: "/uploads/s#{i}.mp3",
          volume: 1.0,
          server_id: server.id,
          uploaded_by_id: owner.id,
          inserted_at: now,
          updated_at: now
        }
      end

    Repo.insert_all(Dissonance.Soundboard.Sound, sounds)

    assert conn |> add_sound(owner, server) |> json_response(201)
    assert %{"error" => "sound_limit"} = conn |> add_sound(owner, server) |> json_response(422)
  end

  test "adding and removing sounds needs \"manage sounds\"", %{conn: conn, owner: owner, member: member, server: server} do
    assert %{"error" => "insufficient permissions"} = conn |> add_sound(member, server) |> json_response(403)

    %{"data" => %{"id" => id}} = conn |> add_sound(owner, server) |> json_response(201)
    assert conn |> as(member) |> delete(~p"/api/servers/#{server.id}/sounds/#{id}") |> json_response(403)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/sounds/#{id}") |> response(204)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/sounds/not-a-uuid") |> json_response(404)
  end

  test "renaming and re-tuning a sound needs \"manage sounds\"", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server
  } do
    %{"data" => %{"id" => id}} = conn |> add_sound(owner, server) |> json_response(201)

    assert %{"error" => "insufficient permissions"} =
             conn |> as(member) |> patch(~p"/api/servers/#{server.id}/sounds/#{id}", %{name: "novo"}) |> json_response(403)

    assert %{"data" => %{"name" => "vine", "emoji" => "💥", "volume" => 0.4, "url" => "/uploads/abc.mp3"}} =
             conn
             |> as(owner)
             |> patch(~p"/api/servers/#{server.id}/sounds/#{id}", %{name: "vine", emoji: "💥", volume: 0.4})
             |> json_response(200)

    assert %{"error" => "invalid_sound"} =
             conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/sounds/#{id}", %{name: ""}) |> json_response(422)

    # The file never changes after upload.
    assert %{"data" => %{"url" => "/uploads/abc.mp3"}} =
             conn
             |> as(owner)
             |> patch(~p"/api/servers/#{server.id}/sounds/#{id}", %{url: "/uploads/other.mp3"})
             |> json_response(200)

    assert conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/sounds/not-a-uuid", %{name: "x"}) |> json_response(404)
  end

  test "rejects files that are not our uploads and bad names", %{conn: conn, owner: owner, server: server} do
    assert %{"error" => "invalid_sound"} =
             conn |> add_sound(owner, server, %{url: "https://evil.example/x.mp3"}) |> json_response(422)

    assert %{"error" => "invalid_sound"} = conn |> add_sound(owner, server, %{name: "  "}) |> json_response(422)
  end
end
