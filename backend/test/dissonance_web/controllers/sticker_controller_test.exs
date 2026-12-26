defmodule DissonanceWeb.StickerControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "stickerctl_#{n}@example.com",
      google_sub: "stickerctl_sub_#{n}",
      display_name: name
    })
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

  defp add_sticker(conn, user, server, attrs \\ %{}) do
    conn
    |> as(user)
    |> post(
      ~p"/api/servers/#{server.id}/stickers",
      Map.merge(
        %{name: "Gato surpreso", url: "/uploads/cat.gif", emoji: "😮", description: "o clássico"},
        attrs
      )
    )
  end

  test "the owner adds a sticker; members see it and can send it anywhere", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server
  } do
    %{
      "data" => %{
        "id" => id,
        "name" => "Gato surpreso",
        "animated" => true,
        "token" => token,
        "emoji" => "😮"
      }
    } =
      conn |> add_sticker(owner, server) |> json_response(201)

    assert token == "<sticker:#{id}>"

    assert %{"data" => [%{"id" => ^id}], "limit" => 30} =
             conn
             |> as(member)
             |> get(~p"/api/servers/#{server.id}/stickers")
             |> json_response(200)

    assert %{"data" => [%{"id" => ^id, "serverName" => "Casa"}]} =
             conn |> as(member) |> get(~p"/api/me/stickers") |> json_response(200)

    # The image and its name are public by id (a DM may show it to anyone).
    assert redirected_to(get(build_conn(), ~p"/api/stickers/#{id}")) == "/uploads/cat.gif"

    assert %{"data" => %{"name" => "Gato surpreso", "animated" => true}} =
             build_conn() |> get(~p"/api/stickers/#{id}/info") |> json_response(200)

    assert build_conn() |> get(~p"/api/stickers/not-a-uuid") |> json_response(404)
  end

  test "managing needs the emoji permission; names unique; files must be our images", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server
  } do
    assert %{"error" => "insufficient permissions"} =
             conn |> add_sticker(member, server) |> json_response(403)

    %{"data" => %{"id" => id}} = conn |> add_sticker(owner, server) |> json_response(201)
    assert %{"error" => "name_taken"} = conn |> add_sticker(owner, server) |> json_response(422)

    assert %{"error" => "invalid_sticker"} =
             conn
             |> add_sticker(owner, server, %{name: "x2", url: "https://evil.example/a.png"})
             |> json_response(422)

    assert %{"error" => "invalid_sticker"} =
             conn
             |> add_sticker(owner, server, %{name: "y", url: "/uploads/a.png"})
             |> json_response(422)

    # Edit name/description/emoji; the file never changes.
    assert %{"data" => %{"name" => "Gato chocado", "url" => "/uploads/cat.gif"}} =
             conn
             |> as(owner)
             |> patch(~p"/api/servers/#{server.id}/stickers/#{id}", %{
               name: "Gato chocado",
               url: "/uploads/other.png"
             })
             |> json_response(200)

    assert conn
           |> as(member)
           |> delete(~p"/api/servers/#{server.id}/stickers/#{id}")
           |> json_response(403)

    assert conn
           |> as(owner)
           |> delete(~p"/api/servers/#{server.id}/stickers/#{id}")
           |> response(204)

    assert %{"data" => []} = conn |> as(member) |> get(~p"/api/me/stickers") |> json_response(200)
  end

  test "up to 30 per server", %{conn: conn, owner: owner, server: server} do
    for i <- 1..30 do
      assert conn |> add_sticker(owner, server, %{name: "s#{i}"}) |> json_response(201)
    end

    assert %{"error" => "sticker_limit"} =
             conn |> add_sticker(owner, server, %{name: "s31"}) |> json_response(422)
  end
end
