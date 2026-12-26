defmodule DissonanceWeb.InboxControllerTest do
  @moduledoc "The inbox: what goes in (mentions, replies, reminders, friends), reading, removing, pruning."

  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, FocusMode, Inbox, Messaging, Reminders, Repo, Servers}
  alias Dissonance.Inbox.Item

  import Ecto.Query

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "inbox_#{n}@example.com",
      google_sub: "inbox_sub_#{n}",
      username: "inbox#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  # A server of `owner` with `members`, and its first channel.
  defp server_with(owner, members) do
    {:ok, server} = Servers.create_server(owner, %{name: "Caixa"})
    Enum.each(members, &({:ok, _} = Servers.add_member(server, &1)))
    {server, hd(Channels.list_channels(server))}
  end

  defp say(conn, author, channel, content, extra \\ %{}) do
    conn
    |> as(author)
    |> post(~p"/api/channels/#{channel.id}/messages", Map.put(extra, :content, content))
    |> json_response(201)
    |> Map.fetch!("message")
  end

  defp inbox(conn, user, params \\ %{}),
    do: conn |> as(user) |> get(~p"/api/inbox", params) |> json_response(200)

  test "rejects anonymous users", %{conn: conn} do
    assert conn |> get(~p"/api/inbox") |> response(401)
    assert conn |> post(~p"/api/inbox/read", %{all: true}) |> response(401)
  end

  describe "mentions and replies" do
    test "a mention by name, a reply, and nothing for a plain message", %{conn: conn} do
      ana = insert_user("Ana")
      bia = insert_user("Bia Lima")
      caio = insert_user("Caio")
      {server, channel} = server_with(ana, [bia, caio])

      bia_id = bia.id
      DissonanceWeb.Endpoint.subscribe("user:#{bia_id}")

      say(conn, ana, channel, "bom dia a todos")
      first = say(conn, ana, channel, "@Bia vem ver isso")
      mine = say(conn, bia, channel, "olha")
      say(conn, caio, channel, "concordo", %{reply_to_id: mine["id"]})

      assert_receive %Phoenix.Socket.Broadcast{
        topic: "user:" <> ^bia_id,
        event: "inbox_item",
        payload: %{kind: "mention"}
      }

      %{"items" => items, "unread" => 2} = inbox(conn, bia)
      assert [%{"kind" => "reply"} = reply, %{"kind" => "mention"} = mention] = items
      assert mention["data"]["messageId"] == first["id"]
      assert mention["data"]["preview"] == "@Bia vem ver isso"
      assert mention["data"]["serverId"] == server.id
      assert mention["data"]["channelName"] == channel.name
      assert mention["data"]["authorName"] == "Ana"
      assert mention["data"]["everyone"] == false
      assert reply["data"]["authorName"] == "Caio"
      refute mention["read"]

      # Nobody else got anything; the author doesn't hear of their own message.
      assert %{"items" => [], "unread" => 0} = inbox(conn, caio)
      assert %{"items" => [], "unread" => 0} = inbox(conn, ana)
    end

    test "@everyone skips a silenced channel; a named mention doesn't", %{conn: conn} do
      ana = insert_user("Ana")
      bia = insert_user("Bia")
      caio = insert_user("Caio")
      {_server, channel} = server_with(ana, [bia, caio])
      {:ok, _} = FocusMode.mute(bia, channel.id)

      say(conn, ana, channel, "@everyone reunião agora")
      assert %{"items" => [%{"data" => %{"everyone" => true}}]} = inbox(conn, caio)
      assert %{"items" => []} = inbox(conn, bia)

      say(conn, ana, channel, "@Bia você também")

      assert %{"items" => [%{"kind" => "mention", "data" => %{"everyone" => false}}]} =
               inbox(conn, bia)
    end

    test "reading the channel reads its mentions; deleting the message removes them", %{
      conn: conn
    } do
      ana = insert_user("Ana")
      bia = insert_user("Bia")
      {_server, channel} = server_with(ana, [bia])

      m1 = say(conn, ana, channel, "@Bia um")
      m2 = say(conn, ana, channel, "@Bia dois")

      :ok = Messaging.mark_read(channel.id, bia.id, m2["id"])

      assert %{"unread" => 0, "items" => [%{"read" => true}, %{"read" => true}]} =
               inbox(conn, bia)

      bia_id = bia.id
      DissonanceWeb.Endpoint.subscribe("user:#{bia_id}")
      {:ok, _} = m1["id"] |> Messaging.get_message() |> Messaging.soft_delete_message()

      assert_receive %Phoenix.Socket.Broadcast{event: "inbox_removed", payload: %{ids: [_]}}
      assert %{"items" => [%{"data" => %{"messageId" => id}}]} = inbox(conn, bia)
      assert id == m2["id"]
    end
  end

  test "a mention of someone already reading the channel comes in read", %{conn: conn} do
    ana = insert_user("Ana")
    bia = insert_user("Bia")
    {server, channel} = server_with(ana, [bia])

    {:ok, message} =
      Messaging.create_message(%{content: "@Bia oi", channel_id: channel.id, author_id: ana.id})

    # Her app marked it read before the inbox got to it.
    :ok = Messaging.mark_read(channel.id, bia.id, message.id)
    message = Dissonance.Repo.preload(message, :author)
    serialized = DissonanceWeb.MessageJSON.message(message)
    Inbox.channel_message([bia.id], [bia.id], server, channel, message, serialized)

    assert %{"unread" => 0, "items" => [%{"kind" => "mention", "read" => true}]} =
             inbox(conn, bia)
  end

  describe "other kinds" do
    test "a due reminder stays in the inbox", %{conn: conn} do
      ana = insert_user("Ana")
      {_server, channel} = server_with(ana, [])

      {:ok, message} =
        Messaging.create_message(%{
          content: "pagar a conta",
          channel_id: channel.id,
          author_id: ana.id
        })

      at = DateTime.utc_now() |> DateTime.add(3600, :second) |> DateTime.to_iso8601()

      {:ok, _} =
        Reminders.create_reminder(ana, %{
          "scope" => "channel",
          "message_id" => message.id,
          "remind_at" => at
        })

      Reminders.claim_due(DateTime.add(DateTime.utc_now(), 7200, :second))
      |> Enum.each(&Reminders.notify/1)

      assert %{"items" => [%{"kind" => "reminder", "data" => data}]} = inbox(conn, ana)
      assert data["preview"] == "pagar a conta"
      assert data["messageId"] == message.id
    end

    test "a friend request, its answer, and a nudge", %{conn: conn} do
      ana = insert_user("Ana")
      bia = insert_user("Bia")

      %{"data" => %{"id" => request_id}} =
        conn
        |> as(ana)
        |> post(~p"/api/friends/requests", %{target: bia.id})
        |> json_response(201)

      assert %{"items" => [%{"kind" => "friend_request", "read" => false, "data" => data}]} =
               inbox(conn, bia)

      assert data["fromName"] == "Ana"
      assert data["friendshipId"] == request_id

      conn
      |> as(bia)
      |> post(~p"/api/friends/requests/#{request_id}/accept")
      |> json_response(200)

      # Answered: read on Bia's side; Ana hears that it was accepted.
      assert %{"unread" => 0} = inbox(conn, bia)

      assert %{"items" => [%{"kind" => "friend_accepted", "data" => %{"fromName" => "Bia"}}]} =
               inbox(conn, ana)

      assert conn |> as(bia) |> post(~p"/api/friends/#{ana.id}/nudge") |> response(204)
      assert %{"items" => [%{"kind" => "nudge"} | _]} = inbox(conn, ana)
    end
  end

  describe "reading and removing" do
    setup do
      user = insert_user("Dani")
      for n <- 1..5, do: Inbox.push([user.id], "nudge", %{fromName: "#{n}"})
      %{user: user}
    end

    test "pages, filters, marks read and removes", %{conn: conn, user: user} do
      %{"items" => items, "unread" => 5} = inbox(conn, user)
      assert Enum.map(items, & &1["data"]["fromName"]) == ~w(5 4 3 2 1)

      %{"items" => page} = inbox(conn, user, %{limit: 2})
      assert Enum.map(page, & &1["data"]["fromName"]) == ~w(5 4)
      %{"items" => next} = inbox(conn, user, %{limit: 2, before: List.last(page)["id"]})
      assert Enum.map(next, & &1["data"]["fromName"]) == ~w(3 2)

      assert %{"items" => []} = inbox(conn, user, %{kinds: "mention,reply"})

      user_id = user.id
      DissonanceWeb.Endpoint.subscribe("user:#{user_id}")

      [first, second | _] = items
      assert conn |> as(user) |> post(~p"/api/inbox/read", %{ids: [first["id"]]}) |> response(204)
      assert_receive %Phoenix.Socket.Broadcast{event: "inbox_read", payload: %{ids: [_]}}
      assert %{"unread" => 4} = inbox(conn, user)

      assert conn |> as(user) |> post(~p"/api/inbox/read", %{all: true}) |> response(204)
      assert_receive %Phoenix.Socket.Broadcast{event: "inbox_read", payload: %{all: true}}
      assert %{"unread" => 0} = inbox(conn, user)

      assert conn |> as(user) |> delete(~p"/api/inbox/#{second["id"]}") |> response(204)
      assert_receive %Phoenix.Socket.Broadcast{event: "inbox_removed"}
      assert %{"items" => rest} = inbox(conn, user)
      assert length(rest) == 4
    end

    test "one person can't touch another's items", %{conn: conn, user: user} do
      other = insert_user("Outro")
      [item | _] = inbox(conn, user)["items"]

      assert conn |> as(other) |> delete(~p"/api/inbox/#{item["id"]}") |> response(404)
      assert conn |> as(other) |> post(~p"/api/inbox/read", %{ids: [item["id"]]}) |> response(204)
      assert %{"unread" => 5, "items" => [_, _, _, _, _]} = inbox(conn, user)
      assert %{"items" => []} = inbox(conn, other)
    end

    test "prune drops old items and keeps the newest 300 per person", %{user: user} do
      long_ago = DateTime.add(DateTime.utc_now(), -91 * 86_400, :second)
      Repo.update_all(from(i in Item, where: i.user_id == ^user.id), set: [inserted_at: long_ago])

      busy = insert_user("Ocupada")
      Inbox.push([busy.id], "nudge", %{fromName: "primeiro"})
      for _ <- 1..300, do: Inbox.push([busy.id], "nudge", %{fromName: "depois"})

      assert Inbox.prune() == 5 + 1
      assert Repo.aggregate(from(i in Item, where: i.user_id == ^user.id), :count) == 0
      assert Repo.aggregate(from(i in Item, where: i.user_id == ^busy.id), :count) == 300
    end
  end
end
