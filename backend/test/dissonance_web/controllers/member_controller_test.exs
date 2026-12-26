defmodule DissonanceWeb.MemberControllerTest do
  use DissonanceWeb.ConnCase, async: true

  import Bitwise

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers
  alias Dissonance.Servers.Permissions

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "memberctl_#{n}@example.com", google_sub: "memberctl_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    owner = insert_user("Dono")
    member = insert_user("Convidado")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, invite} = Servers.create_invite(server, owner)
    {:ok, _} = Servers.consume_invite(invite.code, member)
    %{owner: owner, member: member, server: server, invite: invite}
  end

  test "the owner sees activity, permissions and the invite used", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server,
    invite: invite
  } do
    data =
      conn
      |> as(owner)
      |> get(~p"/api/servers/#{server.id}/members/#{member.id}/overview")
      |> json_response(200)
      |> Map.fetch!("data")

    assert %{"messages" => 0, "links" => 0, "media" => 0} = data
    assert is_integer(data["permissions"])
    assert data["inviteCode"] == invite.code
    assert data["invitedBy"]["id"] == owner.id
  end

  test "lists the member's messages with the channel name", %{conn: conn, owner: owner, member: member, server: server} do
    channel = Dissonance.Channels.list_channels(server) |> Enum.find(&(&1.type == "text"))
    {:ok, _} = Dissonance.Messaging.create_message(%{content: "oi", channel_id: channel.id, author_id: member.id})

    assert [%{"content" => "oi", "channelName" => name}] =
             conn
             |> as(owner)
             |> get(~p"/api/servers/#{server.id}/members/#{member.id}/messages")
             |> json_response(200)
             |> Map.fetch!("data")

    assert name == channel.name

    {:ok, _} = Dissonance.Messaging.create_message(%{content: "Bom dia, 100%", channel_id: channel.id, author_id: member.id})

    found = fn q ->
      conn
      |> as(owner)
      |> get(~p"/api/servers/#{server.id}/members/#{member.id}/messages?#{[q: q]}")
      |> json_response(200)
      |> Map.fetch!("data")
      |> Enum.map(& &1["content"])
    end

    assert found.("BOM") == ["Bom dia, 100%"]
    # "%" is matched literally, not as a wildcard.
    assert found.("0%") == ["Bom dia, 100%"]
    assert found.("%") == ["Bom dia, 100%"]
  end

  test "the owner kicks a member", %{conn: conn, owner: owner, member: member, server: server} do
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/members/#{member.id}") |> response(204)
    refute Servers.member?(server, member)
  end

  test "a ban removes the member and blocks invites", %{conn: conn, owner: owner, member: member, server: server} do
    assert conn |> as(owner) |> post(~p"/api/servers/#{server.id}/members/#{member.id}/ban") |> response(204)
    refute Servers.member?(server, member)

    {:ok, invite} = Servers.create_invite(server, owner)
    assert {:error, :banned} = Servers.consume_invite(invite.code, member)
  end

  test "nobody targets themselves, and members without the permission are refused", %{
    conn: conn,
    owner: owner,
    member: member,
    server: server
  } do
    assert %{"error" => "cannot_moderate_self"} =
             conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/members/#{owner.id}") |> json_response(422)

    assert conn |> as(member) |> delete(~p"/api/servers/#{server.id}/members/#{owner.id}") |> json_response(403)
  end

  test "members without manage members or roles are refused", %{conn: conn, owner: owner, member: member, server: server} do
    assert conn
           |> as(member)
           |> get(~p"/api/servers/#{server.id}/members/#{owner.id}/overview")
           |> json_response(403)
  end

  describe "moderation in calls" do
    test "silencing lasts across calls until lifted: the voice token loses the microphone", %{
      conn: conn,
      owner: owner,
      member: member,
      server: server
    } do
      {:ok, channel} = Dissonance.Channels.create_channel(server, %{name: "Sala", type: "voice"})
      path = ~p"/api/servers/#{server.id}/members/#{member.id}/voice-mute"

      assert conn |> as(owner) |> put(path, %{muted: true}) |> response(204)
      assert Repo.get_by!(Dissonance.Servers.ServerMember, server_id: server.id, user_id: member.id).voice_muted
      assert {:ok, %{canSpeak: false, serverMuted: true}} = Dissonance.Voice.issue_token(channel.id, member)

      assert conn |> as(owner) |> put(path, %{muted: false}) |> response(204)
      assert {:ok, %{canSpeak: true, serverMuted: false}} = Dissonance.Voice.issue_token(channel.id, member)
    end

    test "needs the permission, and a body with muted true or false", %{
      conn: conn,
      owner: owner,
      member: member,
      server: server
    } do
      assert conn
             |> as(member)
             |> put(~p"/api/servers/#{server.id}/members/#{owner.id}/voice-mute", %{muted: true})
             |> json_response(403)

      assert conn
             |> as(owner)
             |> put(~p"/api/servers/#{server.id}/members/#{member.id}/voice-mute", %{muted: "sim"})
             |> json_response(422)

      assert conn
             |> as(member)
             |> post(~p"/api/servers/#{server.id}/members/#{owner.id}/voice-disconnect")
             |> json_response(403)
    end

    test "disconnecting someone who is not in a call says so", %{conn: conn, owner: owner, member: member, server: server} do
      assert %{"error" => "member_not_in_voice"} =
               conn
               |> as(owner)
               |> post(~p"/api/servers/#{server.id}/members/#{member.id}/voice-disconnect")
               |> json_response(409)
    end
  end

  # Where someone is comes from LiveKit, never from presence: the app reports that itself, and
  # one that joins a room without saying so must not escape a moderator.
  describe "moderation reaches someone in a call their app never announced" do
    setup %{server: server, member: member} do
      {:ok, room} = Dissonance.Channels.create_channel(server, %{name: "Sala", type: "voice"})
      {:ok, empty} = Dissonance.Channels.create_channel(server, %{name: "Vazia", type: "voice"})
      Dissonance.FakeLiveKit.put_rooms(%{room.id => [member.id], empty.id => []})
      %{room: room, base: "/api/servers/#{server.id}/members/#{member.id}"}
    end

    test "silencing takes their microphone at once", %{conn: conn, owner: owner, member: member} = ctx do
      assert conn |> as(owner) |> put(ctx.base <> "/voice-mute", %{muted: true}) |> response(204)

      assert_receive {:livekit, "UpdateParticipant", %{"room" => room, "identity" => id, "permission" => allowed}}
      assert room == ctx.room.id and id == member.id
      refute "MICROPHONE" in allowed["can_publish_sources"]

      assert conn |> as(owner) |> put(ctx.base <> "/voice-mute", %{muted: false}) |> response(204)
      assert_receive {:livekit, "UpdateParticipant", %{"permission" => %{"can_publish_sources" => sources}}}
      assert "MICROPHONE" in sources
    end

    test "disconnecting takes them out", %{conn: conn, owner: owner, member: member} = ctx do
      assert conn |> as(owner) |> post(ctx.base <> "/voice-disconnect") |> response(204)

      assert_receive {:livekit, "RemoveParticipant", %{"room" => room, "identity" => id}}
      assert room == ctx.room.id and id == member.id
      assert Dissonance.FakeLiveKit.participants(ctx.room.id) == []

      # Their Cast viewer, had there been one, would go with them (asked of the same rooms).
      Dissonance.FakeLiveKit.put_rooms(%{ctx.room.id => [member.id, "cast:" <> member.id]})
      assert conn |> as(owner) |> post(ctx.base <> "/voice-disconnect") |> response(204)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => "cast:" <> _}}
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => ^id}}

      # Gone now: asking again says so.
      assert %{"error" => "member_not_in_voice"} =
               conn |> as(owner) |> post(ctx.base <> "/voice-disconnect") |> json_response(409)
    end

    test "a timeout takes them out", %{owner: owner, member: member, server: server} = ctx do
      target = Servers.get_membership(server, member)
      {:ok, _} = Servers.timeout_member(target, Servers.get_membership(server, owner), 60)

      assert_receive {:livekit, "RemoveParticipant", %{"room" => room, "identity" => id}}
      assert room == ctx.room.id and id == member.id
    end

    test "a change of roles reaches whoever is in the server's calls", %{member: member, server: server} = ctx do
      stranger = Ecto.UUID.generate()
      Dissonance.FakeLiveKit.put_rooms(%{ctx.room.id => [member.id, stranger, "cast:" <> member.id]})

      Repo.update_all(Dissonance.Servers.ServerMember, set: [voice_muted: true])
      Dissonance.Voice.sync_server_voice_permissions(server.id)

      # Only the member: the other two identities in the room are not people of the server.
      assert_receive {:livekit, "UpdateParticipant", %{"identity" => id, "permission" => allowed}}
      assert id == member.id
      refute "MICROPHONE" in allowed["can_publish_sources"]
      refute_receive {:livekit, "UpdateParticipant", _}, 50
    end

    # Losing "Connect" mid-call takes them out, their Cast viewer too: re-syncing what they may
    # publish would leave them hearing the call.
    test "losing Connect through the default role takes them and their Cast viewer out", ctx do
      %{owner: owner, member: member, server: server} = ctx
      Dissonance.FakeLiveKit.put_rooms(%{ctx.room.id => [member.id, "cast:" <> member.id]})
      default = Servers.get_default_role(server)

      {:ok, _} =
        Servers.update_role(default, Servers.get_membership(server, owner), %{
          "permissions" => without_connect(default.permissions)
        })

      assert_both_removed(member)
    end

    test "losing the only role that granted Connect takes them and their Cast viewer out", ctx do
      %{owner: owner, member: member, server: server} = ctx
      actor = Servers.get_membership(server, owner)
      default = Servers.get_default_role(server)

      {:ok, voice} =
        Servers.create_role(server, actor, %{
          "name" => "Voz",
          "permissions" => Permissions.connect_voice() ||| Permissions.speak_voice()
        })

      {:ok, _} = Servers.add_member_role(Servers.get_membership(server, member), voice, actor)
      {:ok, _} = Servers.update_role(default, actor, %{"permissions" => without_connect(default.permissions)})

      # Still allowed in through the role: the edit above leaves them in the call.
      refute_received {:livekit, "RemoveParticipant", _}

      Dissonance.FakeLiveKit.put_rooms(%{ctx.room.id => [member.id, "cast:" <> member.id]})
      {:ok, _} = Servers.remove_member_role(Servers.get_membership(server, member), voice, actor)

      assert_both_removed(member)
    end

    defp without_connect(permissions), do: permissions &&& bnot(Permissions.connect_voice())

    defp assert_both_removed(member) do
      id = member.id
      cast = "cast:" <> member.id
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => ^cast}}
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => ^id}}
    end

    test "presence saying they are in a room is not what counts", %{conn: conn, owner: owner, member: member} = ctx do
      Dissonance.FakeLiveKit.put_rooms(%{ctx.room.id => []})
      {:ok, _} = DissonanceWeb.Presence.track(self(), "presence:global", member.id, %{voice_channel_id: ctx.room.id})

      assert %{"error" => "member_not_in_voice"} =
               conn |> as(owner) |> post(ctx.base <> "/voice-disconnect") |> json_response(409)
    end

    test "when LiveKit cannot be asked, disconnecting says so instead of 'not in a call'", %{
      conn: conn,
      owner: owner
    } = ctx do
      Dissonance.FakeLiveKit.down()

      assert %{"error" => "voice_unavailable"} =
               conn |> as(owner) |> post(ctx.base <> "/voice-disconnect") |> json_response(502)
    end
  end

  describe "moving someone to another room" do
    setup %{server: server, member: member} do
      {:ok, from} = Dissonance.Channels.create_channel(server, %{name: "Sala 1", type: "voice"})
      {:ok, to} = Dissonance.Channels.create_channel(server, %{name: "Sala 2", type: "voice"})
      %{from: from, to: to, path: ~p"/api/servers/#{server.id}/members/#{member.id}/voice-move"}
    end

    # Puts `user` in `channel` as LiveKit sees it (what the app says in presence does not count).
    defp in_call(user, channel), do: Dissonance.FakeLiveKit.put_rooms(%{channel.id => [user.id]})

    test "tells the member's apps to go to the new room", %{conn: conn, owner: owner, member: member} = ctx do
      in_call(member, ctx.from)
      DissonanceWeb.Endpoint.subscribe("user:#{member.id}")

      assert conn |> as(owner) |> post(ctx.path, %{channel_id: ctx.to.id}) |> response(204)

      assert_receive %Phoenix.Socket.Broadcast{event: "voice_move", payload: payload}
      assert payload.channelId == ctx.to.id
      assert payload.channelName == "Sala 2"
      assert payload.fromChannelId == ctx.from.id
      assert payload.by == "Dono"
    end

    test "moving to the room they are in does nothing", %{conn: conn, owner: owner, member: member} = ctx do
      in_call(member, ctx.from)
      DissonanceWeb.Endpoint.subscribe("user:#{member.id}")

      assert conn |> as(owner) |> post(ctx.path, %{channel_id: ctx.from.id}) |> response(204)
      refute_receive %Phoenix.Socket.Broadcast{event: "voice_move"}
    end

    test "needs the permission, a call, and one of the server's voice channels", %{
      conn: conn,
      owner: owner,
      member: member,
      server: server
    } = ctx do
      # Not in a call.
      Dissonance.FakeLiveKit.put_rooms(%{})

      assert %{"error" => "member_not_in_voice"} =
               conn |> as(owner) |> post(ctx.path, %{channel_id: ctx.to.id}) |> json_response(409)

      in_call(member, ctx.from)

      # Without "move members".
      assert conn
             |> as(member)
             |> post(~p"/api/servers/#{server.id}/members/#{owner.id}/voice-move", %{channel_id: ctx.to.id})
             |> json_response(403)

      # A text channel, a channel of another server, garbage, nothing.
      text = Dissonance.Channels.list_channels(server) |> Enum.find(&(&1.type == "text"))
      assert conn |> as(owner) |> post(ctx.path, %{channel_id: text.id}) |> json_response(404)

      {:ok, other} = Servers.create_server(owner, %{name: "Outra"})
      {:ok, elsewhere} = Dissonance.Channels.create_channel(other, %{name: "Lá", type: "voice"})
      assert conn |> as(owner) |> post(ctx.path, %{channel_id: elsewhere.id}) |> json_response(404)

      assert conn |> as(owner) |> post(ctx.path, %{channel_id: "x"}) |> json_response(404)
      assert conn |> as(owner) |> post(ctx.path, %{}) |> json_response(422)
    end
  end
end
