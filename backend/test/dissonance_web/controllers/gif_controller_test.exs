defmodule DissonanceWeb.GifControllerTest do
  # Not async: the provider comes from process-wide env vars.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, Messaging, Servers}

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "gifctl_#{n}@example.com",
      google_sub: "gifctl_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    for v <- ~w(GIF_PROVIDER KLIPY_API_KEY GIPHY_API_KEY KLIPY_API_URL), do: System.delete_env(v)
    Application.put_env(:dissonance, :gifs_http, plug: {Req.Test, Dissonance.Gifs})
    # Each test starts with a cold cache. CI has no Redis: then there is no
    # cache (nor rate limit) at all, which the code tolerates by design.
    case Redix.command(:redix, ["KEYS", "gifs:*"]) do
      {:ok, [_ | _] = keys} -> Redix.command(:redix, ["DEL" | keys])
      _ -> :ok
    end

    on_exit(fn ->
      for v <- ~w(GIF_PROVIDER KLIPY_API_KEY GIPHY_API_KEY KLIPY_API_URL),
          do: System.delete_env(v)

      Application.delete_env(:dissonance, :gifs_http)
    end)

    %{user: insert_user("Gifeira")}
  end

  defp redis_up?, do: match?({:ok, "PONG"}, Redix.command(:redix, ["PING"]))

  defp klipy_page(title, has_next) do
    %{
      "result" => true,
      "data" => %{
        "data" => [
          %{
            "id" => 42,
            "title" => title,
            "type" => "gif",
            "file" => %{
              "md" => %{
                "gif" => %{
                  "url" => "https://static.klipy.com/ii/a/md.gif",
                  "width" => 498,
                  "height" => 280
                }
              },
              "sm" => %{
                "webp" => %{
                  "url" => "https://static.klipy.com/ii/a/sm.webp",
                  "width" => 220,
                  "height" => 124
                }
              }
            }
          },
          # Sponsored entries are not GIFs: left out.
          %{"id" => 7, "type" => "ad"}
        ],
        "has_next" => has_next
      }
    }
  end

  test "without a key search is off but the status says so", %{conn: conn, user: user} do
    assert %{"data" => %{"provider" => nil}} =
             conn |> as(user) |> get(~p"/api/gifs/status") |> json_response(200)

    assert %{"error" => "gif_search_disabled"} =
             conn |> as(user) |> get(~p"/api/gifs/search?q=hi") |> json_response(404)
  end

  test "KLIPY results are normalized, paged and cached", %{conn: conn, user: user} do
    System.put_env("KLIPY_API_KEY", "k-test")
    me = self()

    Req.Test.stub(Dissonance.Gifs, fn conn ->
      send(me, {:klipy, conn.request_path, conn.query_string})
      Req.Test.json(conn, klipy_page("Hello", true))
    end)

    assert %{"data" => %{"provider" => "klipy"}} =
             conn |> as(user) |> get(~p"/api/gifs/status") |> json_response(200)

    body = conn |> as(user) |> get(~p"/api/gifs/search?q=hello") |> json_response(200)

    assert %{
             "data" => [
               %{
                 "id" => "klipy:42",
                 "title" => "Hello",
                 "url" => "https://static.klipy.com/ii/a/md.gif",
                 "preview" => "https://static.klipy.com/ii/a/sm.webp",
                 "width" => 498,
                 "height" => 280
               }
             ],
             "next" => "2"
           } = body

    assert_received {:klipy, "/api/v1/k-test/gifs/search", query}
    assert query =~ "q=hello"
    # The user's real id never goes to the provider.
    refute query =~ user.id

    # Same search again: from the cache, no second request (when there is a
    # Redis to cache in; without one it simply asks the provider again).
    conn |> as(user) |> get(~p"/api/gifs/search?q=hello") |> json_response(200)

    if redis_up?() do
      refute_received {:klipy, _, _}
    else
      assert_received {:klipy, "/api/v1/k-test/gifs/search", _}
    end

    # Trending is its own endpoint.
    conn |> as(user) |> get(~p"/api/gifs/trending") |> json_response(200)
    assert_received {:klipy, "/api/v1/k-test/gifs/trending", _}
  end

  test "GIPHY results are normalized (tracking query stripped)", %{conn: conn, user: user} do
    System.put_env("GIPHY_API_KEY", "g-test")

    Req.Test.stub(Dissonance.Gifs, fn conn ->
      Req.Test.json(conn, %{
        "data" => [
          %{
            "id" => "abc",
            "title" => "Dance",
            "images" => %{
              "original" => %{
                "url" => "https://media2.giphy.com/media/abc/giphy.gif?cid=xyz",
                "width" => "480",
                "height" => "270"
              },
              "fixed_width" => %{
                "url" => "https://media2.giphy.com/media/abc/200w.gif",
                "webp" => "https://media2.giphy.com/media/abc/200w.webp"
              }
            }
          }
        ],
        "pagination" => %{"total_count" => 100, "count" => 1, "offset" => 0}
      })
    end)

    assert %{
             "data" => [
               %{
                 "id" => "giphy:abc",
                 "url" => "https://media2.giphy.com/media/abc/giphy.gif",
                 "preview" => "https://media2.giphy.com/media/abc/200w.webp",
                 "width" => 480,
                 "height" => 270
               }
             ],
             "next" => "1"
           } = conn |> as(user) |> get(~p"/api/gifs/search?q=dance") |> json_response(200)
  end

  test "a failing provider is a 502, not a crash", %{conn: conn, user: user} do
    System.put_env("KLIPY_API_KEY", "k-test")
    Req.Test.stub(Dissonance.Gifs, fn conn -> Plug.Conn.send_resp(conn, 500, "boom") end)

    assert %{"error" => "gif_provider_unavailable"} =
             conn |> as(user) |> get(~p"/api/gifs/search?q=x") |> json_response(502)
  end

  test "favorites: add, list, no duplicates, only safe URLs, remove", %{conn: conn, user: user} do
    gif = %{
      url: "https://static.klipy.com/ii/a/md.gif",
      preview: "https://static.klipy.com/ii/a/sm.webp",
      width: 498,
      height: 280,
      title: "Hello"
    }

    %{"data" => %{"id" => id, "preview" => "https://static.klipy.com/ii/a/sm.webp"}} =
      conn |> as(user) |> post(~p"/api/me/gifs/favorites", gif) |> json_response(201)

    assert %{"error" => "already_favorite"} =
             conn |> as(user) |> post(~p"/api/me/gifs/favorites", gif) |> json_response(422)

    # Own uploads are fine; other schemes are not.
    assert conn
           |> as(user)
           |> post(~p"/api/me/gifs/favorites", %{url: "/uploads/mine.gif"})
           |> json_response(201)

    assert %{"error" => "invalid_gif"} =
             conn
             |> as(user)
             |> post(~p"/api/me/gifs/favorites", %{url: "javascript:alert(1)"})
             |> json_response(422)

    assert %{"data" => [%{"url" => "/uploads/mine.gif"}, %{"id" => ^id}], "limit" => 500} =
             conn |> as(user) |> get(~p"/api/me/gifs/favorites") |> json_response(200)

    # Someone else can't remove it.
    other = insert_user("Outro")
    assert conn |> as(other) |> delete(~p"/api/me/gifs/favorites/#{id}") |> json_response(404)
    assert conn |> as(user) |> delete(~p"/api/me/gifs/favorites/#{id}") |> response(204)
  end

  test "the server library: GIFs posted there, searchable, members only", %{
    conn: conn,
    user: user
  } do
    {:ok, server} = Servers.create_server(user, %{name: "Casa"})
    {:ok, channel} = Channels.create_channel(server, %{name: "memes", type: "text"})

    {:ok, _} =
      Messaging.create_message(%{
        channel_id: channel.id,
        author_id: user.id,
        content: "quando o deploy passa https://static.klipy.com/ii/a/party.gif"
      })

    {:ok, _} =
      Messaging.create_message(%{
        channel_id: channel.id,
        author_id: user.id,
        content: "só texto, sem gif"
      })

    {:ok, _} =
      Messaging.create_message(%{
        channel_id: channel.id,
        author_id: user.id,
        content: "",
        attachments: [
          %{
            url: "/uploads/dance.gif",
            filename: "dance.gif",
            size: 1000,
            content_type: "image/gif",
            width: 200,
            height: 150
          }
        ]
      })

    assert %{"data" => items} =
             conn |> as(user) |> get(~p"/api/servers/#{server.id}/gifs") |> json_response(200)

    urls = Enum.map(items, & &1["url"])
    assert "https://static.klipy.com/ii/a/party.gif" in urls
    assert "/uploads/dance.gif" in urls
    assert length(urls) == 2

    party = Enum.find(items, &(&1["url"] =~ "party"))
    assert party["title"] == "quando o deploy passa"
    assert party["author"] == "Gifeira"

    # Searching by the message's words.
    assert %{"data" => [%{"url" => "https://static.klipy.com/ii/a/party.gif"}]} =
             conn
             |> as(user)
             |> get(~p"/api/servers/#{server.id}/gifs?q=deploy")
             |> json_response(200)

    outsider = insert_user("De fora")
    assert conn |> as(outsider) |> get(~p"/api/servers/#{server.id}/gifs") |> json_response(403)
  end
end
