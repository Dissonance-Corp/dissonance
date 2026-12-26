defmodule DissonanceWeb.LiveKitWebhookControllerTest do
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts.User
  import Dissonance.LiveKitWebhookFixtures, only: [sign: 1, sign: 2]
  import Ecto.Query, only: [from: 2]
  alias Dissonance.{Channels, Servers}

  setup do
    n = System.unique_integer([:positive])

    user =
      %User{}
      |> User.changeset(%{email: "lk_#{n}@example.com", google_sub: "lk_sub_#{n}", display_name: "Ana"})
      |> Repo.insert!()

    {:ok, server} = Servers.create_server(user, %{name: "Voz"})
    {:ok, room} = Channels.create_channel(server, %{name: "Sala", type: "voice"})
    %{user: user, room: room, server: server}
  end

  defp joined(ctx) do
    Jason.encode!(%{
      "event" => "participant_joined",
      "room" => %{"name" => ctx.room.id},
      "participant" => %{"sid" => "PA_web", "identity" => ctx.user.id, "joinedAt" => "1773144000"},
      "createdAt" => "1773144000"
    })
  end

  defp deliver(conn, body, token) do
    conn
    |> put_req_header("content-type", "application/webhook+json")
    |> then(&if(token, do: put_req_header(&1, "authorization", token), else: &1))
    |> post("/api/webhooks/livekit", body)
  end

  test "a signed event opens a stay in voice", %{conn: conn} = ctx do
    body = joined(ctx)
    assert conn |> deliver(body, sign(body)) |> response(200)
    assert %{rows: [["PA_web"]]} = Repo.query!("SELECT participant_sid FROM voice_sessions")
  end

  test "an unsigned or altered event is refused and not applied", %{conn: conn} = ctx do
    body = joined(ctx)
    assert conn |> deliver(body, nil) |> response(401)
    # Signed for another body: someone changed it on the way.
    assert build_conn() |> deliver(body, sign(body, signed_body: "{}")) |> response(401)
    assert %{rows: []} = Repo.query!("SELECT participant_sid FROM voice_sessions")
  end

  # A voice token can't be taken back: one from before a kick, a ban, a timeout or a silencing
  # still opens the room for up to ten minutes. So whoever LiveKit says joined is checked again.
  describe "whoever joins a server's call is checked again" do
    alias Dissonance.FakeLiveKit
    alias Dissonance.Servers.ServerMember

    setup %{server: server, room: room} do
      n = System.unique_integer([:positive])

      member =
        %User{}
        |> User.changeset(%{email: "lkm_#{n}@example.com", google_sub: "lkm_sub_#{n}", display_name: "Bruno"})
        |> Repo.insert!()

      {:ok, _} = Servers.add_member(server, member)
      FakeLiveKit.put_rooms(%{room.id => [member.id]})
      %{member: member}
    end

    defp arrives(room, identity) do
      body =
        Jason.encode!(%{
          "event" => "participant_joined",
          "room" => %{"name" => room},
          "participant" => %{"sid" => "PA_#{System.unique_integer([:positive])}", "identity" => identity},
          "createdAt" => "1773144000"
        })

      assert build_conn() |> deliver(body, sign(body)) |> response(200)
    end

    defp membership(ctx), do: Servers.get_membership(ctx.server, ctx.member)

    defp set(ctx, changes) do
      Repo.update_all(from(m in ServerMember, where: m.id == ^membership(ctx).id), set: changes)
    end

    test "someone kicked is taken out", ctx do
      {:ok, _} = Servers.remove_member(ctx.server, ctx.member)
      flush_livekit()
      # Back in the room, with a token from before.
      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.member.id]})

      arrives(ctx.room.id, ctx.member.id)
      assert_receive {:livekit, "RemoveParticipant", %{"room" => room, "identity" => id}}
      assert room == ctx.room.id and id == ctx.member.id
    end

    test "someone banned is taken out", ctx do
      {:ok, _} = Servers.ban_member(membership(ctx), Servers.get_membership(ctx.server, ctx.user))
      flush_livekit()
      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.member.id]})

      arrives(ctx.room.id, ctx.member.id)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => id}}
      assert id == ctx.member.id
    end

    test "someone timed out is taken out", ctx do
      until = DateTime.utc_now() |> DateTime.add(600, :second) |> DateTime.truncate(:second)
      set(ctx, timed_out_until: until)

      arrives(ctx.room.id, ctx.member.id)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => id}}
      assert id == ctx.member.id
    end

    test "a suspended account is taken out", ctx do
      now = DateTime.truncate(DateTime.utc_now(), :second)
      Repo.update_all(from(u in User, where: u.id == ^ctx.member.id), set: [suspended_at: now])

      arrives(ctx.room.id, ctx.member.id)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => id}}
      assert id == ctx.member.id
    end

    test "someone silenced gets today's permissions, not the token's", ctx do
      set(ctx, voice_muted: true)

      arrives(ctx.room.id, ctx.member.id)
      assert_receive {:livekit, "UpdateParticipant", %{"identity" => id, "permission" => allowed}}
      assert id == ctx.member.id
      refute "MICROPHONE" in allowed["can_publish_sources"]
      refute_receive {:livekit, "RemoveParticipant", _}, 50
    end

    test "a member who lacks a permission gets what they may do now", ctx do
      # A member has "Speak" but not "Video" unless a role gives it.
      arrives(ctx.room.id, ctx.member.id)

      assert_receive {:livekit, "UpdateParticipant", %{"identity" => id, "permission" => allowed}}
      assert id == ctx.member.id
      assert allowed["can_publish_sources"] == ["MICROPHONE"]
    end

    test "someone with nothing restricted, a Cast viewer and another kind of room are left alone", ctx do
      FakeLiveKit.put_rooms(%{
        ctx.room.id => [ctx.user.id, ctx.member.id, "cast:" <> ctx.member.id],
        "dm:" <> ctx.member.id => [ctx.member.id]
      })

      # The owner may do everything: no call to LiveKit at all. The viewer's person is in the room.
      arrives(ctx.room.id, ctx.user.id)
      arrives(ctx.room.id, "cast:" <> ctx.member.id)
      arrives("dm:" <> ctx.member.id, ctx.member.id)

      refute_receive {:livekit, _, _}, 100
    end

    test "someone taken out at the door takes their Cast viewer along", ctx do
      {:ok, _} = Servers.remove_member(ctx.server, ctx.member)
      flush_livekit()
      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.member.id, "cast:" <> ctx.member.id]})

      arrives(ctx.room.id, ctx.member.id)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => "cast:" <> owner}}
      assert owner == ctx.member.id
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => id}}
      assert id == ctx.member.id
    end

    # A kick or a ban asks LiveKit to take the person out, in the background: let that
    # arrive first, so what the test sees next is the answer to the webhook.
    defp flush_livekit do
      receive do
        {:livekit, _, _} -> flush_livekit()
      after
        200 -> :ok
      end
    end
  end

  # The Cast viewer (`cast:<user id>`) is hidden from the others in the call. It may only be
  # there next to its person, and for as long as they may.
  describe "a Cast viewer follows its person" do
    alias Dissonance.FakeLiveKit

    setup %{server: server} do
      n = System.unique_integer([:positive])

      member =
        %User{}
        |> User.changeset(%{email: "lkc_#{n}@example.com", google_sub: "lkc_sub_#{n}", display_name: "Carla"})
        |> Repo.insert!()

      {:ok, _} = Servers.add_member(server, member)
      %{member: member, viewer: "cast:" <> member.id}
    end

    defp event(name, room, identity) do
      body =
        Jason.encode!(%{
          "event" => name,
          "room" => %{"name" => room},
          "participant" => %{"sid" => "PA_#{System.unique_integer([:positive])}", "identity" => identity},
          "createdAt" => "1773144000"
        })

      assert build_conn() |> deliver(body, sign(body)) |> response(200)
    end

    test "when they leave the call, the viewer is taken out", ctx do
      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.viewer]})

      event("participant_left", ctx.room.id, ctx.member.id)
      assert_receive {:livekit, "RemoveParticipant", %{"room" => room, "identity" => viewer}}
      assert room == ctx.room.id and viewer == ctx.viewer
    end

    test "when they only reconnected (still in the room), the viewer stays", ctx do
      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.member.id, ctx.viewer]})

      event("participant_left", ctx.room.id, ctx.member.id)
      refute_receive {:livekit, _, _}, 100
    end

    test "a viewer that arrives when its person is not in the room is taken out", ctx do
      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.user.id, ctx.viewer]})

      event("participant_joined", ctx.room.id, ctx.viewer)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => viewer}}
      assert viewer == ctx.viewer
    end

    test "a viewer of someone who may no longer be in the call is taken out", ctx do
      # Still connected themselves (an old token), but no longer a member.
      {:ok, _} = Servers.remove_member(ctx.server, ctx.member)
      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.member.id, ctx.viewer]})

      event("participant_joined", ctx.room.id, ctx.viewer)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => viewer}}
      assert viewer == ctx.viewer
    end

    test "a kick, a ban or a timeout takes the viewer out even when the person is not in a call", ctx do
      owner = Servers.get_membership(ctx.server, ctx.user)

      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.viewer]})
      {:ok, _} = Servers.timeout_member(Servers.get_membership(ctx.server, ctx.member), owner, 60)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => viewer}}
      assert viewer == ctx.viewer

      FakeLiveKit.put_rooms(%{ctx.room.id => [ctx.viewer]})
      {:ok, _} = Servers.kick_member(Servers.get_membership(ctx.server, ctx.member), owner)
      assert_receive {:livekit, "RemoveParticipant", %{"identity" => viewer}}
      assert viewer == ctx.viewer
    end
  end
end
