defmodule DissonanceWeb.BansAndTimeoutsTest do
  @moduledoc """
  The list of bans (with the reason), lifting a ban, and timeouts: for a while
  the member reads but can't send, edit, react, vote, start or rename a thread, or join the
  server's calls.
  """
  use DissonanceWeb.ConnCase, async: false

  # ConnCase imports Phoenix.ConnTest and Plug.Conn, which have their own connect/push.
  import Phoenix.ChannelTest, except: [connect: 2, connect: 3, push: 3]
  require Phoenix.ChannelTest

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.{Messaging, Servers}
  alias Dissonance.Servers.ServerMember
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "bans_#{n}@example.com", google_sub: "bans_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp ws_push(socket, event, payload), do: Phoenix.ChannelTest.push(socket, event, payload)

  defp join_as(user, topic) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = Phoenix.ChannelTest.connect(UserSocket, %{"token" => token})
    {:ok, _, socket} = subscribe_and_join(socket, topic, %{})
    socket
  end

  setup do
    owner = insert_user("Dono")
    member = insert_user("Bruno")
    other = insert_user("Carla")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, invite} = Servers.create_invite(server, owner)
    {:ok, _} = Servers.consume_invite(invite.code, member)
    {:ok, _} = Servers.consume_invite(invite.code, other)
    channel = Repo.get_by!(Channel, server_id: server.id, is_default: true)
    %{owner: owner, member: member, other: other, server: server, invite: invite, channel: channel}
  end

  describe "bans" do
    test "listed with who banned, when and why; lifting lets them join again", ctx do
      %{conn: conn, owner: owner, member: member, server: server, invite: invite} = ctx

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/members/#{member.id}/ban", %{reason: "  spam no geral  "})
             |> response(204)

      assert [ban] =
               build_conn() |> as(owner) |> get(~p"/api/servers/#{server.id}/bans") |> json_response(200) |> Map.fetch!("data")

      assert %{"userId" => uid, "displayName" => "Bruno", "reason" => "spam no geral", "bannedBy" => %{"id" => oid}} = ban
      assert uid == member.id and oid == owner.id
      assert ban["bannedAt"]
      assert {:error, :banned} = Servers.consume_invite(invite.code, member)

      assert build_conn() |> as(owner) |> delete(~p"/api/servers/#{server.id}/bans/#{member.id}") |> response(204)
      assert [] = build_conn() |> as(owner) |> get(~p"/api/servers/#{server.id}/bans") |> json_response(200) |> Map.fetch!("data")
      assert {:ok, _} = Servers.consume_invite(invite.code, member)
    end

    test "a ban without a reason", %{conn: conn, owner: owner, member: member, server: server} do
      assert conn |> as(owner) |> post(~p"/api/servers/#{server.id}/members/#{member.id}/ban") |> response(204)
      assert [%{"reason" => nil}] = build_conn() |> as(owner) |> get(~p"/api/servers/#{server.id}/bans") |> json_response(200) |> Map.fetch!("data")
    end

    test "only who can manage members sees or lifts bans", ctx do
      %{conn: conn, owner: owner, member: member, other: other, server: server} = ctx
      {:ok, _} = Servers.ban_member(Repo.get_by!(ServerMember, server_id: server.id, user_id: member.id), Repo.get_by!(ServerMember, server_id: server.id, user_id: owner.id))

      assert conn |> as(other) |> get(~p"/api/servers/#{server.id}/bans") |> json_response(403)
      assert build_conn() |> as(other) |> delete(~p"/api/servers/#{server.id}/bans/#{member.id}") |> json_response(403)
      assert Servers.banned?(server.id, member.id)
    end

    test "lifting a ban that doesn't exist is not found", %{conn: conn, owner: owner, other: other, server: server} do
      assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/bans/#{other.id}") |> json_response(404)
      assert build_conn() |> as(owner) |> delete(~p"/api/servers/#{server.id}/bans/not-an-id") |> json_response(404)
    end
  end

  describe "timeouts" do
    defp time_out(conn, owner, server, member, body),
      do: conn |> as(owner) |> put(~p"/api/servers/#{server.id}/members/#{member.id}/timeout", body)

    test "shows in the member list until it ends; 0 lifts it", %{conn: conn, owner: owner, member: member, server: server} do
      assert time_out(conn, owner, server, member, %{seconds: 600, reason: "calma"}) |> response(204)

      members = build_conn() |> as(owner) |> get(~p"/api/servers/#{server.id}") |> json_response(200) |> get_in(["data", "members"])
      assert %{"timedOutUntil" => until} = Enum.find(members, &(&1["userId"] == member.id))
      {:ok, until, _} = DateTime.from_iso8601(until)
      assert DateTime.diff(until, DateTime.utc_now()) in 590..600
      assert Repo.get_by!(ServerMember, server_id: server.id, user_id: member.id).timeout_reason == "calma"

      assert time_out(build_conn(), owner, server, member, %{seconds: 0}) |> response(204)
      members = build_conn() |> as(owner) |> get(~p"/api/servers/#{server.id}") |> json_response(200) |> get_in(["data", "members"])
      assert %{"timedOutUntil" => nil} = Enum.find(members, &(&1["userId"] == member.id))
    end

    test "only the offered lengths", %{conn: conn, owner: owner, member: member, server: server} do
      assert %{"error" => "invalid_duration"} = time_out(conn, owner, server, member, %{seconds: 42}) |> json_response(422)
      assert %{"error" => "invalid_duration"} = time_out(build_conn(), owner, server, member, %{seconds: "600"}) |> json_response(422)
    end

    test "the same rank rules as kicking", %{conn: conn, owner: owner, member: member, other: other, server: server} do
      assert time_out(conn, member, server, other, %{seconds: 60}) |> json_response(403)
      assert %{"error" => "member_hierarchy"} = time_out(build_conn(), member, server, owner, %{seconds: 60}) |> json_response(403)
      assert %{"error" => "cannot_moderate_self"} = time_out(build_conn(), owner, server, owner, %{seconds: 60}) |> json_response(422)
    end

    test "a timed-out member can't send, over the socket or REST", %{conn: conn, owner: owner, member: member, server: server, channel: channel} do
      s = join_as(member, "channel:#{channel.id}")
      assert time_out(conn, owner, server, member, %{seconds: 300}) |> response(204)

      ref = ws_push(s, "new_message", %{"content" => "oi"})
      assert_reply ref, :error, %{reason: "timed_out", until: %DateTime{}}, 1_000

      assert %{"error" => "timed_out", "until" => _} =
               build_conn() |> as(member) |> post(~p"/api/channels/#{channel.id}/messages", %{content: "oi"}) |> json_response(403)

      refute Repo.get_by(Dissonance.Messaging.Message, content: "oi")
    end

    test "nor react; the others still can", ctx do
      %{conn: conn, owner: owner, member: member, other: other, server: server, channel: channel} = ctx
      {:ok, msg} = Messaging.create_message(%{content: "reaja", channel_id: channel.id, author_id: owner.id})
      s = join_as(member, "channel:#{channel.id}")
      assert time_out(conn, owner, server, member, %{seconds: 60}) |> response(204)

      ref = ws_push(s, "add_reaction", %{"message_id" => msg.id, "emoji" => "👍"})
      assert_reply ref, :error, %{reason: "timed_out"}, 1_000

      o = join_as(other, "channel:#{channel.id}")
      ref = ws_push(o, "add_reaction", %{"message_id" => msg.id, "emoji" => "👍"})
      assert_reply ref, :ok, %{}, 1_000
    end

    test "nor create or vote on the server's polls", ctx do
      %{conn: conn, owner: owner, member: member, server: server} = ctx
      {:ok, polls} = Dissonance.Channels.create_channel(server, %{name: "enquetes", type: "polls"})
      params = %{scope: "channel", channel_id: polls.id, title: "Pizza?", options: ["sim", "não"]}
      %{"poll" => poll} = conn |> as(owner) |> post(~p"/api/polls", params) |> json_response(201)

      assert time_out(build_conn(), owner, server, member, %{seconds: 60}) |> response(204)

      assert %{"error" => "timed_out"} = build_conn() |> as(member) |> post(~p"/api/polls", params) |> json_response(403)

      option = hd(poll["options"])["id"]
      assert %{"error" => "timed_out"} = build_conn() |> as(member) |> post(~p"/api/polls/#{poll["id"]}/votes", %{option_id: option}) |> json_response(403)
    end

    test "nor edit what they wrote", ctx do
      %{conn: conn, owner: owner, member: member, server: server, channel: channel} = ctx
      {:ok, msg} = Messaging.create_message(%{content: "antes", channel_id: channel.id, author_id: member.id})
      s = join_as(member, "channel:#{channel.id}")
      assert time_out(conn, owner, server, member, %{seconds: 60}) |> response(204)

      ref = ws_push(s, "edit_message", %{"message_id" => msg.id, "content" => "depois"})
      assert_reply ref, :error, %{reason: "timed_out"}, 1_000
      assert Repo.get!(Dissonance.Messaging.Message, msg.id).content == "antes"
    end

    test "nor start a thread, nor rename or archive their own", ctx do
      %{conn: conn, owner: owner, member: member, server: server, channel: channel} = ctx
      {:ok, msg} = Messaging.create_message(%{content: "assunto", channel_id: channel.id, author_id: owner.id})
      {:ok, other_msg} = Messaging.create_message(%{content: "outro", channel_id: channel.id, author_id: owner.id})

      %{"data" => %{"id" => thread_id}} =
        build_conn() |> as(member) |> post(~p"/api/channels/#{channel.id}/messages/#{msg.id}/thread", %{name: "meu"}) |> json_response(201)

      assert time_out(conn, owner, server, member, %{seconds: 60}) |> response(204)

      assert %{"error" => "timed_out", "until" => _} =
               build_conn() |> as(member) |> post(~p"/api/channels/#{channel.id}/messages/#{other_msg.id}/thread") |> json_response(403)

      assert %{"error" => "timed_out"} =
               build_conn() |> as(member) |> patch(~p"/api/threads/#{thread_id}", %{name: "renomeado"}) |> json_response(403)

      assert %{"error" => "timed_out"} =
               build_conn() |> as(member) |> patch(~p"/api/threads/#{thread_id}", %{archived: true}) |> json_response(403)

      assert Repo.get!(Channel, thread_id).name == "meu"
      # A moderator still can.
      assert build_conn() |> as(owner) |> patch(~p"/api/threads/#{thread_id}", %{name: "renomeado"}) |> json_response(200)
    end

    test "nor join the server's calls", %{conn: conn, owner: owner, member: member, server: server} do
      {:ok, voice} = Dissonance.Channels.create_channel(server, %{name: "Sala", type: "voice"})
      assert time_out(conn, owner, server, member, %{seconds: 60}) |> response(204)

      assert %{"error" => "timed_out", "until" => _} =
               build_conn() |> as(member) |> post(~p"/api/channels/#{voice.id}/voice/token") |> json_response(403)

      assert Dissonance.Voice.joinable_channel(voice.id, member) == :error
    end

    test "ends on its own", %{owner: owner, member: member, server: server, channel: channel} do
      sm = Repo.get_by!(ServerMember, server_id: server.id, user_id: member.id)
      past = DateTime.utc_now() |> DateTime.add(-5, :second) |> DateTime.truncate(:second)
      sm |> Ecto.Changeset.change(timed_out_until: past) |> Repo.update!()

      assert Servers.timed_out_until(server.id, member.id) == nil
      s = join_as(member, "channel:#{channel.id}")
      ref = ws_push(s, "new_message", %{"content" => "voltei"})
      assert_reply ref, :ok, %{id: _}, 1_000
      _ = owner
    end
  end
end
