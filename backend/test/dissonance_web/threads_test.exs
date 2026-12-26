defmodule DissonanceWeb.ThreadsTest do
  @moduledoc "Threads off a message."
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.{Accounts, Channels, Messaging, Repo, Servers, Threads}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel

  defp user!(name) do
    n = System.unique_integer([:positive])

    Repo.insert!(%User{
      username: "#{name}#{n}",
      email: "#{name}#{n}@example.com",
      display_name: "#{String.capitalize(name)}#{n}"
    })
  end

  defp as(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> init_test_session(%{token: token})
  end

  # Owner Ana, members Bruno and Carla; a message by Ana in the text channel.
  defp world do
    ana = user!("ana")
    bruno = user!("bruno")
    carla = user!("carla")
    {:ok, server} = Servers.create_server(ana, %{name: "Threads"})
    {:ok, _} = Servers.add_member(server, bruno)
    {:ok, _} = Servers.add_member(server, carla)
    channel = server |> Channels.list_channels() |> Enum.find(&(&1.type == "text"))

    {:ok, msg} =
      Messaging.create_message(%{
        content: "Vamos falar da release\nmais detalhes",
        channel_id: channel.id,
        author_id: ana.id
      })

    %{ana: ana, bruno: bruno, carla: carla, server: server, channel: channel, msg: msg}
  end

  defp start!(w, user, name \\ nil) do
    as(user)
    |> post(
      "/api/channels/#{w.channel.id}/messages/#{w.msg.id}/thread",
      if(name, do: %{name: name}, else: %{})
    )
    |> json_response(201)
    |> Map.get("data")
  end

  defp post_in(thread_id, user, content) do
    as(user)
    |> post("/api/channels/#{thread_id}/messages", %{content: content})
    |> json_response(201)
  end

  test "starting a thread: named from the message, out of the channel list, the channel hears it" do
    w = world()
    DissonanceWeb.Endpoint.subscribe("channel:#{w.channel.id}")

    t = start!(w, w.bruno)
    assert t["name"] == "Vamos falar da release"
    assert t["parentMessageId"] == w.msg.id
    assert t["messageCount"] == 0 and t["archived"] == false and t["following"] == true
    assert_receive %Phoenix.Socket.Broadcast{event: "thread_updated", payload: %{id: id}}
    assert id == t["id"]

    # Never in the channel lists.
    refute Enum.any?(Channels.list_channels(w.server), &(&1.id == t["id"]))
    detail = as(w.ana) |> get("/api/servers/#{w.server.id}") |> json_response(200)
    all = inspect(detail)
    refute all =~ t["id"]

    # One per message.
    assert as(w.carla)
           |> post("/api/channels/#{w.channel.id}/messages/#{w.msg.id}/thread", %{name: "outro"})
           |> json_response(409)
  end

  test "posting: the author follows, the count goes up, the parent message carries the summary" do
    w = world()
    t = start!(w, w.ana, "Release")
    DissonanceWeb.Endpoint.subscribe("channel:#{w.channel.id}")

    post_in(t["id"], w.bruno, "eu topo")
    post_in(t["id"], w.bruno, "sexta?")

    assert_receive %Phoenix.Socket.Broadcast{event: "thread_updated", payload: %{messageCount: 1}}
    assert_receive %Phoenix.Socket.Broadcast{event: "thread_updated", payload: %{messageCount: 2}}
    assert Threads.following?(t["id"], w.bruno.id)

    %{"messages" => msgs} =
      as(w.carla) |> get("/api/channels/#{w.channel.id}/messages") |> json_response(200)

    parent = Enum.find(msgs, &(&1["id"] == w.msg.id))
    assert %{"name" => "Release", "messageCount" => 2} = parent["thread"]

    # The thread's own messages are in its own channel.
    %{"messages" => in_thread} =
      as(w.carla) |> get("/api/channels/#{t["id"]}/messages") |> json_response(200)

    # Same second: the order between them is not the point here.
    assert Enum.map(in_thread, & &1["content"]) |> Enum.sort() == ["eu topo", "sexta?"]
    refute Enum.any?(msgs, &(&1["content"] == "eu topo"))
  end

  test "only followers and the mentioned hear about a thread message" do
    w = world()
    t = start!(w, w.ana)
    for u <- [w.ana, w.bruno, w.carla], do: DissonanceWeb.Endpoint.subscribe("user:#{u.id}")

    post_in(t["id"], w.bruno, "alguém?")
    ana_id = w.ana.id
    carla_id = w.carla.id

    assert_receive %Phoenix.Socket.Broadcast{
      topic: "user:" <> ^ana_id,
      event: "new_server_message",
      payload: payload
    }

    # The clients know where a thread hangs off.
    assert payload.parentChannelId == w.channel.id and payload.channelId == t["id"]

    refute_receive %Phoenix.Socket.Broadcast{
                     topic: "user:" <> ^carla_id,
                     event: "new_server_message"
                   },
                   100

    post_in(t["id"], w.bruno, "@#{w.carla.display_name} olha isso")

    assert_receive %Phoenix.Socket.Broadcast{
      topic: "user:" <> ^carla_id,
      event: "new_server_message"
    }

    # Unfollowing silences it, and posting again doesn't undo that.
    as(w.ana) |> delete("/api/threads/#{t["id"]}/follow") |> json_response(200)
    post_in(t["id"], w.ana, "vou sair")
    refute Threads.following?(t["id"], w.ana.id)
    flush_mailbox()
    post_in(t["id"], w.bruno, "tchau")

    refute_receive %Phoenix.Socket.Broadcast{
                     topic: "user:" <> ^ana_id,
                     event: "new_server_message"
                   },
                   100
  end

  test "someone kicked, banned or gone no longer hears about the threads they followed" do
    w = world()
    dani = user!("dani")
    {:ok, _} = Servers.add_member(w.server, dani)
    t = start!(w, w.ana)
    for u <- [w.bruno, w.carla, dani], do: post_in(t["id"], u, "sigo")
    for u <- [w.bruno, w.carla, dani], do: assert(Threads.following?(t["id"], u.id))

    owner = Servers.get_membership(w.server, w.ana)
    {:ok, _} = Servers.kick_member(Servers.get_membership(w.server, w.bruno), owner)
    {:ok, _} = Servers.ban_member(Servers.get_membership(w.server, w.carla), owner)
    {:ok, _} = Servers.remove_member(w.server, dani)

    for u <- [w.bruno, w.carla, dani] do
      refute Threads.following?(t["id"], u.id)
      DissonanceWeb.Endpoint.subscribe("user:#{u.id}")
    end

    flush_mailbox()
    post_in(t["id"], w.ana, "só para quem ficou")
    refute_receive %Phoenix.Socket.Broadcast{event: "new_server_message"}, 100

    # Back in the server: not following what they followed before.
    {:ok, _} = Servers.add_member(w.server, dani)
    refute Threads.following?(t["id"], dani.id)
    post_in(t["id"], w.ana, "de novo")
    refute_receive %Phoenix.Socket.Broadcast{event: "new_server_message"}, 100
  end

  test "a follower who is not in the server is never in the audience" do
    w = world()
    t = start!(w, w.ana)
    thread = Repo.get!(Channel, t["id"])
    stranger = user!("eva")
    now = DateTime.truncate(DateTime.utc_now(), :second)

    # As someone removed before their follows were dropped with the membership.
    Repo.insert!(%Threads.ThreadMember{
      thread_id: thread.id,
      user_id: stranger.id,
      followed: true,
      inserted_at: now,
      updated_at: now
    })

    post_in(t["id"], w.bruno, "sigo")
    assert Threads.audience(thread, w.ana.id, "oi") == [w.bruno.id]

    DissonanceWeb.Endpoint.subscribe("user:#{stranger.id}")
    post_in(t["id"], w.ana, "segredo")
    refute_receive %Phoenix.Socket.Broadcast{event: "new_server_message"}, 100
  end

  test "rename and archive: the starter or a moderator; posting brings it back" do
    w = world()
    t = start!(w, w.bruno)

    assert as(w.carla) |> patch("/api/threads/#{t["id"]}", %{name: "x"}) |> json_response(403)

    assert %{"data" => %{"name" => "Novo nome"}} =
             as(w.bruno)
             |> patch("/api/threads/#{t["id"]}", %{name: "Novo nome"})
             |> json_response(200)

    # The owner moderates.
    assert %{"data" => %{"archived" => true}} =
             as(w.ana)
             |> patch("/api/threads/#{t["id"]}", %{archived: true})
             |> json_response(200)

    post_in(t["id"], w.carla, "voltei")

    assert %{"data" => %{"archived" => false}} =
             as(w.carla) |> get("/api/threads/#{t["id"]}") |> json_response(200)
  end

  test "a week without messages archives it, worked out when reading" do
    w = world()
    t = start!(w, w.ana)
    post_in(t["id"], w.ana, "oi")

    old =
      NaiveDateTime.utc_now()
      |> NaiveDateTime.add(-8 * 86_400, :second)
      |> NaiveDateTime.truncate(:second)

    Repo.update_all(from(m in Dissonance.Messaging.Message, where: m.channel_id == ^t["id"]),
      set: [inserted_at: old]
    )

    assert [%{archived: true}] = Threads.list(w.channel.id)

    assert %{"data" => [%{"archived" => true}]} =
             as(w.carla) |> get("/api/channels/#{w.channel.id}/threads") |> json_response(200)
  end

  test "deleting: the channel hears it and the messages go" do
    w = world()
    t = start!(w, w.bruno)
    post_in(t["id"], w.bruno, "algo")
    DissonanceWeb.Endpoint.subscribe("channel:#{w.channel.id}")

    assert as(w.carla) |> delete("/api/threads/#{t["id"]}") |> json_response(403)
    assert as(w.bruno) |> delete("/api/threads/#{t["id"]}") |> response(204)
    assert_receive %Phoenix.Socket.Broadcast{event: "thread_deleted", payload: %{id: id}}
    assert id == t["id"]
    refute Repo.get(Channel, t["id"])

    assert Repo.aggregate(
             from(m in Dissonance.Messaging.Message, where: m.channel_id == ^t["id"]),
             :count
           ) == 0
  end

  test "not in a thread, not for strangers" do
    w = world()
    t = start!(w, w.ana)

    {:ok, inner} =
      Messaging.create_message(%{content: "dentro", channel_id: t["id"], author_id: w.ana.id})

    assert as(w.ana)
           |> post("/api/channels/#{t["id"]}/messages/#{inner.id}/thread", %{})
           |> json_response(422)

    stranger = user!("estranho")
    assert as(stranger) |> get("/api/threads/#{t["id"]}") |> json_response(404)
    assert as(stranger) |> get("/api/channels/#{w.channel.id}/threads") |> json_response(403)

    assert as(stranger)
           |> post("/api/channels/#{w.channel.id}/messages/#{w.msg.id}/thread", %{})
           |> json_response(403)
  end

  defp flush_mailbox do
    receive do
      _ -> flush_mailbox()
    after
      50 -> :ok
    end
  end
end
