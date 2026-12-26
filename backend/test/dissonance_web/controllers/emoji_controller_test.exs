defmodule DissonanceWeb.EmojiControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "emojictl_#{n}@example.com", google_sub: "emojictl_sub_#{n}", display_name: name})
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

  defp add_emoji(conn, user, server, attrs \\ %{}) do
    conn
    |> as(user)
    |> post(~p"/api/servers/#{server.id}/emojis", Map.merge(%{name: "party_parrot", url: "/uploads/abc.gif"}, attrs))
  end

  test "the owner adds an emoji; members see it in the server and in their usable list", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server
  } do
    %{"data" => %{"id" => id, "name" => "party_parrot", "animated" => true, "token" => token}} =
      conn |> add_emoji(owner, server) |> json_response(201)

    assert token == "<a:party_parrot:#{id}>"

    assert %{"data" => [%{"id" => ^id}], "limit" => 50} =
             conn |> as(member) |> get(~p"/api/servers/#{server.id}/emojis") |> json_response(200)

    assert %{"data" => [%{"id" => ^id, "serverName" => "Casa", "serverId" => server_id}]} =
             conn |> as(member) |> get(~p"/api/me/emojis") |> json_response(200)

    assert server_id == server.id
  end

  test "managing emoji needs \"manage emoji\"", %{conn: conn, owner: owner, member: member, server: server} do
    assert %{"error" => "insufficient permissions"} = conn |> add_emoji(member, server) |> json_response(403)

    %{"data" => %{"id" => id}} = conn |> add_emoji(owner, server) |> json_response(201)

    assert conn |> as(member) |> patch(~p"/api/servers/#{server.id}/emojis/#{id}", %{name: "x2"}) |> json_response(403)
    assert conn |> as(member) |> delete(~p"/api/servers/#{server.id}/emojis/#{id}") |> json_response(403)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/emojis/#{id}") |> response(204)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/emojis/not-a-uuid") |> json_response(404)
  end

  test "renames, refusing bad and taken names", %{conn: conn, owner: owner, server: server} do
    %{"data" => %{"id" => id}} = conn |> add_emoji(owner, server) |> json_response(201)
    conn |> add_emoji(owner, server, %{name: "blob", url: "/uploads/b.png"}) |> json_response(201)

    assert %{"data" => %{"name" => "parrot", "token" => "<a:parrot:" <> _}} =
             conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/emojis/#{id}", %{name: "parrot"}) |> json_response(200)

    assert %{"error" => "name_taken"} =
             conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/emojis/#{id}", %{name: "blob"}) |> json_response(422)

    assert %{"error" => "invalid_emoji"} =
             conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/emojis/#{id}", %{name: "com espaço"}) |> json_response(422)
  end

  test "rejects names and files that don't fit", %{conn: conn, owner: owner, server: server} do
    for attrs <- [%{name: "x"}, %{name: "has space"}, %{url: "https://evil.example/x.png"}, %{url: "/uploads/x.mp3"}] do
      assert %{"error" => "invalid_emoji"} = conn |> add_emoji(owner, server, attrs) |> json_response(422)
    end

    conn |> add_emoji(owner, server) |> json_response(201)
    assert %{"error" => "name_taken"} = conn |> add_emoji(owner, server) |> json_response(422)
  end

  test "stops at 50 per server", %{conn: conn, owner: owner, server: server} do
    for i <- 1..50 do
      conn |> add_emoji(owner, server, %{name: "e#{i}", url: "/uploads/e#{i}.png"}) |> json_response(201)
    end

    assert %{"error" => "emoji_limit"} = conn |> add_emoji(owner, server, %{name: "one_more"}) |> json_response(422)
  end

  test "the image is public by id", %{conn: conn, owner: owner, server: server} do
    %{"data" => %{"id" => id}} = conn |> add_emoji(owner, server, %{url: "/uploads/p.png"}) |> json_response(201)

    resp = get(build_conn(), "/api/emojis/#{id}")
    assert redirected_to(resp, 302) == "/uploads/p.png"
    assert get(build_conn(), "/api/emojis/#{Ecto.UUID.generate()}") |> json_response(404)
  end

  test "outsiders can't list a server's emoji", %{conn: conn, owner: owner, server: server} do
    conn |> add_emoji(owner, server) |> json_response(201)
    stranger = insert_user("Estranho")
    assert conn |> as(stranger) |> get(~p"/api/servers/#{server.id}/emojis") |> json_response(403)
    assert %{"data" => []} = conn |> as(stranger) |> get(~p"/api/me/emojis") |> json_response(200)
  end
end
