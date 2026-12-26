defmodule DissonanceWeb.ServerActivityControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, FocusMode, Messaging, Servers}

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "activity_#{n}@example.com",
      google_sub: "activity_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp activity(conn, user) do
    conn |> as(user) |> get("/api/me/server-activity") |> json_response(200) |> Map.fetch!("data")
  end

  defp setup_server do
    owner = insert_user("Owner")
    friend = insert_user("Friend")
    {:ok, server} = Servers.create_server(owner, %{name: "Activity"})
    {:ok, _} = Servers.add_member(server, friend)
    text = Enum.find(Channels.list_channels(server), &(&1.type == "text"))
    {:ok, voice} = Channels.create_channel(server, %{name: "Sala", type: "voice"})
    # `joined_at` and message timestamps have second precision: let a second pass so
    # messages sent by the tests are clearly after everybody joined.
    Process.sleep(1100)
    {owner, friend, server, text, voice}
  end

  defp say(channel, author, content \\ "oi") do
    {:ok, msg} =
      Messaging.create_message(%{content: content, channel_id: channel.id, author_id: author.id})

    msg
  end

  defp unread_for(data, channel), do: Enum.find(data["unread"], &(&1["channelId"] == channel.id))

  test "requires authentication", %{conn: conn} do
    assert conn |> get("/api/me/server-activity") |> json_response(401)
  end

  test "lists the voice channels of my servers only", %{conn: conn} do
    {owner, _friend, server, _text, voice} = setup_server()
    stranger = insert_user("Stranger")
    {:ok, other} = Servers.create_server(stranger, %{name: "Other"})
    {:ok, other_voice} = Channels.create_channel(other, %{name: "Privada", type: "voice"})

    ids = activity(conn, owner)["voiceChannels"] |> Enum.map(& &1["channelId"])

    assert voice.id in ids
    refute other_voice.id in ids

    assert %{"serverId" => sid} =
             Enum.find(activity(conn, owner)["voiceChannels"], &(&1["channelId"] == voice.id))

    assert sid == server.id
  end

  test "counts messages from other people as unread", %{conn: conn} do
    {owner, friend, _server, text, _voice} = setup_server()
    say(text, friend)
    say(text, friend)

    assert %{"count" => 2} = unread_for(activity(conn, owner), text)
  end

  test "ignores my own, deleted and welcome messages", %{conn: conn} do
    {owner, friend, _server, text, _voice} = setup_server()
    say(text, owner)
    {:ok, _} = Messaging.soft_delete_message(say(text, friend))

    Repo.insert!(%Messaging.Message{
      content: "bem-vindo",
      channel_id: text.id,
      author_id: friend.id,
      kind: "welcome"
    })

    assert unread_for(activity(conn, owner), text) == nil
  end

  test "only counts what came after the last message I read", %{conn: conn} do
    {owner, friend, _server, text, _voice} = setup_server()
    first = say(text, friend)
    Process.sleep(1100)
    :ok = Messaging.mark_read(text.id, owner.id, first.id)
    say(text, friend)

    assert %{"count" => 1} = unread_for(activity(conn, owner), text)
  end

  test "does not count history from before I joined", %{conn: conn} do
    {owner, friend, server, text, _voice} = setup_server()
    say(text, owner)
    newcomer = insert_user("Newcomer")
    {:ok, _} = Servers.add_member(server, newcomer)

    assert unread_for(activity(conn, newcomer), text) == nil

    Process.sleep(1100)
    say(text, friend)
    assert %{"count" => 1} = unread_for(activity(conn, newcomer), text)
  end

  test "a silenced channel never counts", %{conn: conn} do
    {owner, friend, _server, text, _voice} = setup_server()
    say(text, friend)
    {:ok, _} = FocusMode.mute(owner, text.id)

    assert unread_for(activity(conn, owner), text) == nil
  end

  test "does not leak channels of servers I am not in", %{conn: conn} do
    {_owner, friend, _server, text, _voice} = setup_server()
    say(text, friend)
    outsider = insert_user("Outsider")

    data = activity(conn, outsider)
    assert data["unread"] == []
    assert data["voiceChannels"] == []
  end
end
