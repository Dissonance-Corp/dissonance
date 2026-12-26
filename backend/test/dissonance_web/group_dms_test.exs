defmodule DissonanceWeb.GroupDmsTest do
  @moduledoc """
  Group DMs through the API and the sockets: the routes, what each person's
  apps are told, and a removed member's open socket leaving the conversation.
  """
  use DissonanceWeb.ConnCase, async: false

  import Phoenix.ChannelTest,
    only: [subscribe_and_join: 3, assert_reply: 3, assert_broadcast: 2, assert_push: 2]

  require Phoenix.ChannelTest

  alias Dissonance.{Accounts, DirectMessaging}
  alias Dissonance.Accounts.User
  alias DissonanceWeb.{Endpoint, UserSocket}

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@example.com",
      google_sub: "#{name}_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp socket_for(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = Phoenix.ChannelTest.connect(UserSocket, %{"token" => token})
    socket
  end

  setup do
    ana = user("Ana")
    bruno = user("Bruno")
    carla = user("Carla")
    dani = user("Dani")
    Enum.each([bruno, carla, dani], &(:ok = Dissonance.DataCase.befriend(ana, &1)))
    %{ana: ana, bruno: bruno, carla: carla, dani: dani}
  end

  defp group(%{ana: ana, bruno: bruno, carla: carla}, name \\ "Trio") do
    {:ok, conv} = DirectMessaging.create_group(ana, [bruno.id, carla.id], name)
    conv
  end

  test "POST /api/dm with several friends creates a group and tells everyone in it", %{
    conn: conn,
    ana: ana,
    bruno: bruno,
    carla: carla
  } do
    Enum.each([ana, bruno, carla], &Endpoint.subscribe("user:#{&1.id}"))

    json =
      conn
      |> as(ana)
      |> post(~p"/api/dm", %{userIds: [bruno.id, carla.id], name: "Jogatina"})
      |> json_response(201)

    data = json["data"]
    assert data["kind"] == "group" and data["name"] == "Jogatina" and data["ownerId"] == ana.id
    assert data["recipient"] == nil and data["canSend"] == true

    assert Enum.map(data["members"], & &1["displayName"]) |> Enum.sort() == [
             "Ana",
             "Bruno",
             "Carla"
           ]

    refute Enum.any?(data["members"], &Map.has_key?(&1, "email"))

    for person <- [ana, bruno, carla] do
      topic = "user:#{person.id}"

      assert_receive %Phoenix.Socket.Broadcast{
        topic: ^topic,
        event: "conversation_created",
        payload: %{conversation_id: id}
      }

      assert id == data["id"]
    end
  end

  test "POST /api/dm: one id in the list opens the one-to-one conversation; a stranger is refused",
       %{conn: conn, ana: ana, bruno: bruno, carla: carla} do
    one = conn |> as(ana) |> post(~p"/api/dm", %{userIds: [bruno.id]}) |> json_response(201)
    assert one["data"]["kind"] == "direct" and one["data"]["recipient"]["id"] == bruno.id

    # Bruno isn't Carla's friend: he can't put her in a group.
    assert %{"error" => "not_friends"} =
             conn
             |> as(bruno)
             |> post(~p"/api/dm", %{userIds: [ana.id, carla.id]})
             |> json_response(403)

    assert %{"error" => "too_few"} =
             conn
             |> as(ana)
             |> post(~p"/api/dm", %{userIds: [bruno.id, bruno.id]})
             |> json_response(422)
  end

  test "GET /api/dm leaves groups out unless asked",
       %{conn: conn, ana: ana, bruno: bruno} = ctx do
    conv = group(ctx)
    {:ok, direct} = DirectMessaging.open_conversation(ana.id, bruno.id)

    plain = conn |> as(ana) |> get(~p"/api/dm") |> json_response(200)
    assert Enum.map(plain["data"], & &1["id"]) == [direct.id]
    assert hd(plain["data"])["recipient"]["id"] == bruno.id

    all = conn |> as(ana) |> get(~p"/api/dm?groups=true") |> json_response(200)
    assert Enum.sort(Enum.map(all["data"], & &1["id"])) == Enum.sort([direct.id, conv.id])
  end

  test "a group message reaches the others as new_group_dm, and not who blocked its author",
       %{conn: conn, ana: ana, bruno: bruno, carla: carla} = ctx do
    conv = group(ctx)
    {:ok, _} = Dissonance.Blocks.block(carla, bruno.id)
    Enum.each([ana, bruno, carla], &Endpoint.subscribe("user:#{&1.id}"))

    conn
    |> as(bruno)
    |> post(~p"/api/dm/#{conv.id}/messages", %{content: "oi, grupo"})
    |> json_response(201)

    ana_topic = "user:#{ana.id}"

    assert_receive %Phoenix.Socket.Broadcast{
      topic: ^ana_topic,
      event: "new_group_dm",
      payload: %{conversationId: id, message: %{content: "oi, grupo", kind: "default"}}
    }

    assert id == conv.id
    carla_topic = "user:#{carla.id}"
    refute_receive %Phoenix.Socket.Broadcast{topic: ^carla_topic, event: "new_group_dm"}, 100
    # Never the one-to-one event: apps from before groups would count unread for it.
    refute_receive %Phoenix.Socket.Broadcast{event: "new_dm"}, 50
  end

  test "a one-to-one message still arrives as new_dm", %{conn: conn, ana: ana, bruno: bruno} do
    {:ok, direct} = DirectMessaging.open_conversation(ana.id, bruno.id)
    Endpoint.subscribe("user:#{bruno.id}")

    conn
    |> as(ana)
    |> post(~p"/api/dm/#{direct.id}/messages", %{content: "oi"})
    |> json_response(201)

    assert_receive %Phoenix.Socket.Broadcast{
      event: "new_dm",
      payload: %{message: %{content: "oi"}}
    }
  end

  test "PATCH /api/dm/:id renames: a line in the conversation, and everyone's list refreshes",
       %{conn: conn, bruno: bruno, carla: carla} = ctx do
    conv = group(ctx)
    Endpoint.subscribe("dm:#{conv.id}")
    Endpoint.subscribe("user:#{carla.id}")

    json =
      conn |> as(bruno) |> patch(~p"/api/dm/#{conv.id}", %{name: "Sexta"}) |> json_response(200)

    assert json["data"]["name"] == "Sexta"

    assert_receive %Phoenix.Socket.Broadcast{
      event: "new_message",
      payload: %{kind: "renamed", meta: %{"name" => "Sexta"}, authorId: author}
    }

    assert author == bruno.id

    assert_receive %Phoenix.Socket.Broadcast{
      event: "conversation_updated",
      payload: %{conversation_id: id}
    }

    assert id == conv.id

    assert conn
           |> as(bruno)
           |> patch(~p"/api/dm/#{conv.id}", %{iconUrl: "https://evil.example/x.png"})
           |> json_response(422)

    assert conn
           |> as(user("Fora"))
           |> patch(~p"/api/dm/#{conv.id}", %{name: "x"})
           |> json_response(403)
  end

  test "POST /api/dm/:id/members adds a friend, who is told about the conversation",
       %{conn: conn, ana: ana, bruno: bruno, dani: dani} = ctx do
    conv = group(ctx)
    Endpoint.subscribe("user:#{dani.id}")
    Endpoint.subscribe("dm:#{conv.id}")

    # Dani is Ana's friend, not Bruno's.
    assert %{"error" => "not_friends"} =
             conn
             |> as(bruno)
             |> post(~p"/api/dm/#{conv.id}/members", %{userIds: [dani.id]})
             |> json_response(403)

    json =
      conn
      |> as(ana)
      |> post(~p"/api/dm/#{conv.id}/members", %{userIds: [dani.id]})
      |> json_response(200)

    assert length(json["data"]["members"]) == 4

    assert_receive %Phoenix.Socket.Broadcast{
      event: "conversation_created",
      payload: %{conversation_id: id}
    }

    assert id == conv.id

    assert_receive %Phoenix.Socket.Broadcast{
      event: "new_message",
      payload: %{kind: "member_added", meta: %{"users" => [%{"name" => "Dani"}]}}
    }

    assert %{"error" => "nothing_to_add"} =
             conn
             |> as(ana)
             |> post(~p"/api/dm/#{conv.id}/members", %{userIds: [dani.id]})
             |> json_response(422)
  end

  test "DELETE /api/dm/:id/members/:user_id: the owner removes, anyone leaves",
       %{conn: conn, ana: ana, bruno: bruno, carla: carla} = ctx do
    conv = group(ctx)
    Endpoint.subscribe("user:#{carla.id}")

    assert %{"error" => "not_owner"} =
             conn
             |> as(bruno)
             |> delete(~p"/api/dm/#{conv.id}/members/#{carla.id}")
             |> json_response(403)

    assert conn |> as(ana) |> delete(~p"/api/dm/#{conv.id}/members/#{carla.id}") |> response(204)

    assert_receive %Phoenix.Socket.Broadcast{
      event: "conversation_removed",
      payload: %{conversation_id: id}
    }

    assert id == conv.id

    # Carla can't read it any more.
    assert conn |> as(carla) |> get(~p"/api/dm/#{conv.id}") |> json_response(403)
    assert conn |> as(carla) |> get(~p"/api/dm/#{conv.id}/messages") |> json_response(403)

    # Bruno leaves; then Ana, the last one: the conversation is gone.
    assert conn
           |> as(bruno)
           |> delete(~p"/api/dm/#{conv.id}/members/#{bruno.id}")
           |> response(204)

    assert conn |> as(ana) |> delete(~p"/api/dm/#{conv.id}/members/#{ana.id}") |> response(204)
    assert conn |> as(ana) |> get(~p"/api/dm/#{conv.id}") |> json_response(403)
  end

  test "a removed member's open socket leaves the conversation",
       %{conn: conn, ana: ana, bruno: bruno, carla: carla} = ctx do
    conv = group(ctx)
    {:ok, _, carla_socket} = subscribe_and_join(socket_for(carla), "dm:#{conv.id}", %{})
    Process.monitor(carla_socket.channel_pid)

    # In the group she writes, friends with Bruno or not.
    ref = Phoenix.ChannelTest.push(carla_socket, "new_message", %{"content" => "oi"})
    assert_reply ref, :ok, %{id: _}
    assert_broadcast "new_message", %{content: "oi"}

    assert conn |> as(ana) |> delete(~p"/api/dm/#{conv.id}/members/#{carla.id}") |> response(204)
    assert_push "removed", %{}
    assert_receive {:DOWN, _, :process, _, _}

    # And she can't join again, while Bruno still can.
    assert {:error, %{reason: "not_a_member"}} =
             subscribe_and_join(socket_for(carla), "dm:#{conv.id}", %{})

    assert {:ok, _, _} = subscribe_and_join(socket_for(bruno), "dm:#{conv.id}", %{})
  end

  test "a line about the group can't be edited, deleted or pinned, even by who caused it",
       %{bruno: bruno} = ctx do
    conv = group(ctx)
    {:ok, %{message: line}} = DirectMessaging.update_group(conv.id, bruno, %{name: "Sexta"})
    {:ok, _, s} = subscribe_and_join(socket_for(bruno), "dm:#{conv.id}", %{})

    for {event, payload} <- [
          {"edit_message", %{"message_id" => line.id, "content" => "Bruno é o dono"}},
          {"delete_message", %{"message_id" => line.id}},
          {"pin_message", %{"message_id" => line.id}}
        ] do
      ref = Phoenix.ChannelTest.push(s, event, payload)
      assert_reply ref, :error, %{reason: "not_found"}
    end

    assert Repo.get!(Dissonance.DirectMessaging.DirectMessage, line.id).content == nil
  end

  test "creating groups is limited per person", %{
    conn: conn,
    ana: ana,
    bruno: bruno,
    carla: carla
  } do
    for _ <- 1..10 do
      assert conn
             |> as(ana)
             |> post(~p"/api/dm", %{userIds: [bruno.id, carla.id]})
             |> json_response(201)
    end

    assert conn |> as(ana) |> post(~p"/api/dm", %{userIds: [bruno.id, carla.id]}) |> response(429)
  end
end
