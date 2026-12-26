defmodule DissonanceWeb.MessageWindowTest do
  @moduledoc """
  A plan with `messages_shown` shows the server's newest N messages, counted over all its
  channels; the older ones are kept and come back with another plan (docs/hosting-plans.md).
  """

  # Not async: turns billing on for the whole application.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, Messaging, Plans, Servers}
  alias Dissonance.Messaging.Message
  alias Dissonance.Plans.Plan

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "window_#{n}@example.com",
      google_sub: "window_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp billing(on?) do
    before = Application.get_env(:dissonance, Plans)
    Application.put_env(:dissonance, Plans, billing: on?)

    on_exit(fn ->
      if before,
        do: Application.put_env(:dissonance, Plans, before),
        else: Application.delete_env(:dissonance, Plans)
    end)
  end

  defp show(count) do
    plan = Repo.get!(Plan, "free")

    plan
    |> Ecto.Changeset.change(limits: Map.put(plan.limits, "messages_shown", count))
    |> Repo.update!()
  end

  # A message sent `minutes` ago (created now, then moved back: the window goes by time).
  defp post(channel, author, content, minutes) do
    {:ok, message} =
      Messaging.create_message(%{content: content, channel_id: channel.id, author_id: author.id})

    at =
      NaiveDateTime.utc_now()
      |> NaiveDateTime.add(-minutes * 60)
      |> NaiveDateTime.truncate(:second)

    Repo.update_all(from(m in Message, where: m.id == ^message.id), set: [inserted_at: at])
    message
  end

  defp contents(messages), do: Enum.map(messages, & &1.content)

  # Eight messages, oldest first, alternating between the two channels: "msg 1" (80
  # minutes ago, in `geral`) to "msg 8" (10 minutes ago, in `outro`).
  setup do
    billing(true)
    show(5)

    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    [geral] = Channels.list_channels(server)
    {:ok, outro} = Channels.create_channel(server, %{name: "outro", type: "text"})

    messages =
      for n <- 1..8 do
        post(if(rem(n, 2) == 1, do: geral, else: outro), owner, "msg #{n}", (9 - n) * 10)
      end

    %{owner: owner, server: server, geral: geral, outro: outro, messages: messages}
  end

  describe "the newest messages of the server" do
    test "are the ones each channel shows", %{geral: geral, outro: outro} do
      assert contents(Messaging.list_messages(geral.id)) == ["msg 5", "msg 7"]
      assert contents(Messaging.list_messages(outro.id)) == ["msg 4", "msg 6", "msg 8"]
    end

    test "end the history: nothing older comes with `before_id`", %{
      geral: geral,
      messages: messages
    } do
      fifth = Enum.at(messages, 4)
      assert Messaging.list_messages(geral.id, before_id: fifth.id) == []
    end

    test "are the ones search finds", %{server: server} do
      %{results: results} = Messaging.search_messages(server.id, text: "msg")

      assert results |> Enum.map(fn {m, _channel} -> m.content end) |> Enum.sort() == [
               "msg 4",
               "msg 5",
               "msg 6",
               "msg 7",
               "msg 8"
             ]

      assert %{results: []} = Messaging.search_messages(server.id, text: "msg 1")
    end

    test "are the ones among the pinned", %{geral: geral, messages: messages} do
      {:ok, _} = Messaging.pin_message(Enum.at(messages, 0))
      {:ok, _} = Messaging.pin_message(Enum.at(messages, 6))

      assert contents(Messaging.list_pinned_messages(geral.id)) == ["msg 7"]
    end

    test "are the ones a moderator sees of a member", %{server: server, owner: owner} do
      membership = Servers.get_membership(server, owner)

      shown =
        membership |> Servers.member_messages() |> Enum.map(fn {m, _channel} -> m.content end)

      assert Enum.sort(shown) == ["msg 4", "msg 5", "msg 6", "msg 7", "msg 8"]
    end

    test "move forward with every new message", %{owner: owner, geral: geral, outro: outro} do
      post(geral, owner, "msg 9", 1)

      assert contents(Messaging.list_messages(geral.id)) == ["msg 5", "msg 7", "msg 9"]
      assert contents(Messaging.list_messages(outro.id)) == ["msg 6", "msg 8"]
    end
  end

  describe "deleting" do
    test "does not bring an older message back", %{geral: geral, outro: outro, messages: messages} do
      {:ok, _} = Messaging.soft_delete_message(Enum.at(messages, 7))
      {:ok, _} = Messaging.soft_delete_message(Enum.at(messages, 5))

      assert contents(Messaging.list_messages(outro.id)) == ["msg 4"]
      # "msg 3" stays out: the deleted ones keep their place in the count.
      assert contents(Messaging.list_messages(geral.id)) == ["msg 5", "msg 7"]
    end
  end

  describe "the older messages" do
    test "are kept, and come back when the server is paid", %{server: server, geral: geral} do
      assert Repo.aggregate(Message, :count) == 8

      {:ok, paid} = Plans.set_plan(server, "paid", 5)
      assert Plans.messages_cutoff(paid) == nil
      assert contents(Messaging.list_messages(geral.id)) == ["msg 1", "msg 3", "msg 5", "msg 7"]

      {:ok, free} = Plans.set_plan(paid, "free")
      assert contents(Messaging.list_messages(geral.id)) == ["msg 5", "msg 7"]

      {:ok, _} = Plans.set_plan(free, "legacy")
      assert contents(Messaging.list_messages(geral.id)) == ["msg 1", "msg 3", "msg 5", "msg 7"]
    end

    test "are all there where hosting is not charged", %{server: server, geral: geral} do
      billing(false)

      assert Plans.messages_cutoff(server) == nil
      assert Plans.messages_cutoff(server.id) == nil
      assert Plans.messages_cutoff_for_channel(geral.id) == nil
      assert contents(Messaging.list_messages(geral.id)) == ["msg 1", "msg 3", "msg 5", "msg 7"]
    end
  end

  describe "the cutoff" do
    test "is nil while the server has fewer messages than the plan shows", %{
      server: server,
      geral: geral
    } do
      show(8)
      assert Plans.messages_cutoff(server) != nil

      show(9)
      assert Plans.messages_cutoff(server) == nil
      assert length(Messaging.list_messages(geral.id)) == 4
    end

    test "is when the Nth newest message was sent", %{server: server, messages: messages} do
      fourth = Repo.get!(Message, Enum.at(messages, 3).id)
      assert Plans.messages_cutoff(server) == fourth.inserted_at
      assert Plans.messages_cutoff(server.id) == fourth.inserted_at
    end

    test "a plan that shows none shows none", %{geral: geral} do
      show(0)
      assert Messaging.list_messages(geral.id) == []
    end

    test "nothing for a server or a channel that does not exist" do
      assert Plans.messages_cutoff(Ecto.UUID.generate()) == nil
      assert Plans.messages_cutoff_for_channel(Ecto.UUID.generate()) == nil
    end

    test "is kept for a few seconds when the cache is on", %{
      server: server,
      owner: owner,
      geral: geral
    } do
      Application.put_env(:dissonance, :plans_cutoff_cache_seconds, 30)

      on_exit(fn ->
        Application.put_env(:dissonance, :plans_cutoff_cache_seconds, 0)
        Redix.command(:redix, ["DEL", "plans:cutoff:#{server.id}:5"])
      end)

      first = Plans.messages_cutoff(server)
      post(geral, owner, "msg 9", 1)

      # Kept in Redis; without one it is simply computed again.
      if match?({:ok, "PONG"}, Redix.command(:redix, ["PING"])) do
        assert Plans.messages_cutoff(server) == first
      else
        assert NaiveDateTime.compare(Plans.messages_cutoff(server), first) == :gt
      end

      # Without the cache it has moved to the next message.
      Application.put_env(:dissonance, :plans_cutoff_cache_seconds, 0)
      assert NaiveDateTime.compare(Plans.messages_cutoff(server), first) == :gt
    end
  end

  describe "GET /api/channels/:id/messages" do
    test "says the history ends because of the plan", %{conn: conn, owner: owner, geral: geral} do
      body =
        conn |> as(owner) |> get(~p"/api/channels/#{geral.id}/messages") |> json_response(200)

      assert Enum.map(body["messages"], & &1["content"]) == ["msg 5", "msg 7"]
      assert body["has_more"] == false
      assert body["older_hidden"] == true
    end

    test "does not say it while there is more to load", %{conn: conn, owner: owner, geral: geral} do
      body =
        conn
        |> as(owner)
        |> get(~p"/api/channels/#{geral.id}/messages?limit=1")
        |> json_response(200)

      assert Enum.map(body["messages"], & &1["content"]) == ["msg 7"]
      assert body["has_more"] == true
      assert body["older_hidden"] == false
    end

    test "does not say it on a server that shows everything", %{
      conn: conn,
      owner: owner,
      server: server,
      geral: geral
    } do
      {:ok, _} = Plans.set_plan(server, "paid", 5)

      body =
        conn |> as(owner) |> get(~p"/api/channels/#{geral.id}/messages") |> json_response(200)

      assert length(body["messages"]) == 4
      assert body["older_hidden"] == false
    end
  end
end
