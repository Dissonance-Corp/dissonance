defmodule DissonanceWeb.AutoModControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, AutoMod, Channels, Messaging, Repo, Servers}
  alias Dissonance.Accounts.User

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "amc_#{n}@example.com", google_sub: "amc_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup %{conn: conn} do
    ana = insert_user("Ana")
    bruno = insert_user("Bruno")
    {:ok, server} = Servers.create_server(ana, %{name: "Gaming Night"})
    {:ok, _} = Servers.add_member(server, bruno)
    %{conn: conn, ana: ana, bruno: bruno, server: server}
  end

  test "the owner turns it on with banned words; members can't see or change it", %{conn: conn, ana: ana, bruno: bruno, server: server} do
    body =
      conn
      |> as(ana)
      |> patch("/api/servers/#{server.id}/automod", %{"enabled" => true, "words" => ["noob lixo", " ", "Noob Lixo"]})
      |> json_response(200)

    assert %{"enabled" => true, "words" => ["noob lixo"], "open" => 0} = body["data"]
    assert conn |> as(bruno) |> get("/api/servers/#{server.id}/automod") |> json_response(403)
    assert conn |> as(bruno) |> patch("/api/servers/#{server.id}/automod", %{"enabled" => false}) |> json_response(403)

    # Members are told it is on.
    assert %{"autoModeration" => true} = conn |> as(bruno) |> get("/api/servers/#{server.id}") |> json_response(200) |> Map.get("data", %{}) |> then(&(&1["server"] || &1))
  end

  test "moderators list the flags and resolve them", %{conn: conn, ana: ana, bruno: bruno, server: server} do
    {:ok, server} = AutoMod.update_settings(server, %{automod_enabled: true, automod_words: ["noob lixo"]})
    channel = hd(Channels.list_channels(server))

    {:ok, msg} =
      %Messaging.Message{}
      |> Messaging.Message.changeset(%{content: "noob lixo", channel_id: channel.id, author_id: bruno.id})
      |> Repo.insert()

    {:ok, flag} = AutoMod.check_message(msg.id)

    assert [%{"id" => id, "content" => "noob lixo", "categories" => ["words"], "author" => %{"displayName" => "Bruno"}}] =
             conn |> as(ana) |> get("/api/servers/#{server.id}/automod/flags") |> json_response(200) |> Map.get("data")

    assert id == flag.id
    assert conn |> as(bruno) |> get("/api/servers/#{server.id}/automod/flags") |> json_response(403)

    assert %{"status" => "dismissed", "reviewedBy" => %{"displayName" => "Ana"}} =
             conn
             |> as(ana)
             |> post("/api/servers/#{server.id}/automod/flags/#{id}/resolve", %{"action" => "dismiss"})
             |> json_response(200)
             |> Map.get("data")

    assert conn |> as(ana) |> post("/api/servers/#{server.id}/automod/flags/#{id}/resolve", %{"action" => "dismiss"}) |> json_response(409)
  end
end
