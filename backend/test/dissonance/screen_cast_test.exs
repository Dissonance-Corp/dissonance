defmodule Dissonance.ScreenCastTest do
  # Changes the process environment (the Cast settings), so it cannot run alongside other tests.
  use Dissonance.DataCase, async: false

  alias Dissonance.{Accounts.User, Channels, ScreenCast, Servers}

  @vars ~w(CAST_APPLICATION_ID CAST_RECEIVER_URL LIVEKIT_CAST_URL LIVEKIT_URL LIVEKIT_API_KEY LIVEKIT_API_SECRET)

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "cast_#{n}@example.com", google_sub: "cast_sub_#{n}", display_name: "Cast #{n}"})
    |> Repo.insert!()
  end

  defp decode_claims(jwt) do
    [_header, payload, _sig] = String.split(jwt, ".")
    payload |> Base.url_decode64!(padding: false) |> Jason.decode!()
  end

  setup do
    saved = Map.new(@vars, &{&1, System.get_env(&1)})
    on_exit(fn -> Enum.each(saved, fn {k, v} -> if v, do: System.put_env(k, v), else: System.delete_env(k) end) end)

    System.put_env("CAST_APPLICATION_ID", "ABC12345")
    System.put_env("CAST_RECEIVER_URL", "https://Receiver.Example.com/receiver/")
    System.put_env("LIVEKIT_URL", "wss://lk.example.com")
    System.delete_env("LIVEKIT_CAST_URL")
    System.put_env("LIVEKIT_API_KEY", "key")
    System.put_env("LIVEKIT_API_SECRET", "secret")

    owner = insert_user()
    member = insert_user()
    stranger = insert_user()
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, voice} = Channels.create_channel(server, %{name: "Sala", type: "voice"})
    {:ok, text} = Channels.create_channel(server, %{name: "Papo", type: "text"})
    {:ok, _} = Servers.add_member(server, member)

    # The member is in the call, as LiveKit sees it: Cast is only for someone who is.
    Dissonance.FakeLiveKit.put_rooms(%{voice.id => [member.id]})

    %{owner: owner, member: member, stranger: stranger, voice: voice, text: text}
  end

  describe "configuration" do
    test "is on only when the application id and the Receiver's address are both set" do
      assert ScreenCast.enabled?()
      assert ScreenCast.public_config() == %{enabled: true, applicationId: "ABC12345"}

      System.delete_env("CAST_RECEIVER_URL")
      refute ScreenCast.enabled?()
      assert ScreenCast.public_config() == %{enabled: false}

      System.put_env("CAST_RECEIVER_URL", "https://receiver.example.com")
      System.put_env("CAST_APPLICATION_ID", "")
      refute ScreenCast.enabled?()
    end

    test "the Receiver's origin is normalized: lowercase, no path, default port dropped" do
      assert ScreenCast.receiver_origin() == "https://receiver.example.com"

      System.put_env("CAST_RECEIVER_URL", "https://receiver.example.com:8443/x")
      assert ScreenCast.receiver_origin() == "https://receiver.example.com:8443"

      System.put_env("CAST_RECEIVER_URL", "not a url")
      assert ScreenCast.receiver_origin() == nil
    end
  end

  describe "launch/2" do
    test "gives a member of the server a short-lived token", ctx do
      assert {:ok, %{launchToken: token, expiresIn: 120}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      assert is_binary(token)
    end

    test "refuses a stranger, a text channel and an unknown channel", ctx do
      assert {:error, :not_allowed} = ScreenCast.launch(ctx.voice.id, ctx.stranger)
      assert {:error, :not_allowed} = ScreenCast.launch(ctx.text.id, ctx.member)
      assert {:error, :not_allowed} = ScreenCast.launch(Ecto.UUID.generate(), ctx.member)
      assert {:error, :not_allowed} = ScreenCast.launch("not-a-uuid", ctx.member)
    end

    test "refuses when Cast is not configured", ctx do
      System.delete_env("CAST_APPLICATION_ID")
      assert {:error, :cast_disabled} = ScreenCast.launch(ctx.voice.id, ctx.member)
    end

    test "a sharer does not widen access: a stranger is still refused", ctx do
      assert {:error, :not_allowed} = ScreenCast.launch(ctx.voice.id, ctx.stranger, to_string(ctx.owner.id))
    end

    test "refuses a member who is not in the call: the hidden spectator is never there alone", ctx do
      # The owner may join, but is not in the room.
      assert {:error, :not_in_call} = ScreenCast.launch(ctx.voice.id, ctx.owner)
    end

    test "what the app says in presence is not being in the call", ctx do
      {:ok, _} = DissonanceWeb.Presence.track(self(), "presence:global", ctx.owner.id, %{voice_channel_id: ctx.voice.id})
      assert {:error, :not_in_call} = ScreenCast.launch(ctx.voice.id, ctx.owner)
    end

    test "refuses when LiveKit cannot say who is in the call", ctx do
      Dissonance.FakeLiveKit.down()
      assert {:error, :not_in_call} = ScreenCast.launch(ctx.voice.id, ctx.member)
    end
  end

  describe "authorize/1" do
    test "trades the launch token for a hidden, read-only LiveKit token", ctx do
      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member)

      assert {:ok, grant} = ScreenCast.authorize(launch)
      assert grant.url == "wss://lk.example.com"
      assert grant.room == ctx.voice.id
      assert grant.identity == to_string(ctx.member.id)

      claims = decode_claims(grant.token)
      assert claims["sub"] == "cast:" <> to_string(ctx.member.id)
      assert claims["iss"] == "key"
      assert claims["video"]["room"] == ctx.voice.id
      assert claims["video"]["hidden"] == true
      assert claims["video"]["canPublish"] == false
      assert claims["video"]["canPublishData"] == false
      assert claims["video"]["canSubscribe"] == true
      assert claims["exp"] - claims["nbf"] <= 5 * 60 + 300
    end

    test "hands back whose screen was being watched, so the TV plays only that one", ctx do
      sharer = to_string(ctx.owner.id)
      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member, sharer)
      assert {:ok, %{sharer: ^sharer}} = ScreenCast.authorize(launch)
    end

    test "no sharer when none was named, or when it is not a usable name", ctx do
      {:ok, %{launchToken: none}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      assert {:ok, %{sharer: nil}} = ScreenCast.authorize(none)

      for bad <- ["", 42, %{"a" => 1}, String.duplicate("x", 129)] do
        {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member, bad)
        assert {:ok, %{sharer: nil}} = ScreenCast.authorize(launch)
      end
    end

    test "uses LIVEKIT_CAST_URL when set, because the TV may reach LiveKit by another address", ctx do
      System.put_env("LIVEKIT_CAST_URL", "wss://tv.example.com")
      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      assert {:ok, %{url: "wss://tv.example.com"}} = ScreenCast.authorize(launch)
    end

    test "a launch token works once: a second Receiver with the same one gets nothing", ctx do
      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      assert {:ok, _} = ScreenCast.authorize(launch)
      assert {:error, :invalid_launch} = ScreenCast.authorize(launch)
    end

    test "two Receivers racing with the same token: only one gets in", ctx do
      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member)

      results =
        1..8
        |> Enum.map(fn _ ->
          Task.async(fn -> ScreenCast.authorize(launch) end)
        end)
        |> Enum.map(&Task.await/1)

      assert Enum.count(results, &match?({:ok, _}, &1)) == 1
    end

    test "each launch gives a new token, so casting again works", ctx do
      {:ok, %{launchToken: first}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      {:ok, %{launchToken: second}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      assert first != second
      assert {:ok, _} = ScreenCast.authorize(first)
      assert {:ok, _} = ScreenCast.authorize(second)
    end

    test "a correctly signed token without an id (from before single use) is refused", ctx do
      old = Phoenix.Token.sign(DissonanceWeb.Endpoint, "dissonance screen cast launch", %{"cid" => ctx.voice.id, "uid" => ctx.member.id})
      assert {:error, :invalid_launch} = ScreenCast.authorize(old)
    end

    test "gives nothing to someone who left the call after launching", ctx do
      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      Dissonance.FakeLiveKit.put_rooms(%{ctx.voice.id => []})

      assert {:error, :invalid_launch} = ScreenCast.authorize(launch)
    end

    test "gives nothing to someone who left the server after launching", ctx do
      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      server = Repo.get!(Dissonance.Servers.Server, ctx.voice.server_id)
      {:ok, _} = Servers.remove_member(server, ctx.member)

      assert {:error, :invalid_launch} = ScreenCast.authorize(launch)
    end

    test "rejects a forged, tampered or foreign token", ctx do
      assert {:error, :invalid_launch} = ScreenCast.authorize("nope")
      assert {:error, :invalid_launch} = ScreenCast.authorize(nil)

      {:ok, %{launchToken: launch}} = ScreenCast.launch(ctx.voice.id, ctx.member)
      assert {:error, :invalid_launch} = ScreenCast.authorize(launch <> "x")

      # Signed with another purpose (salt): never accepted as a launch token.
      other = Phoenix.Token.sign(DissonanceWeb.Endpoint, "something else", %{"cid" => ctx.voice.id, "uid" => ctx.member.id})
      assert {:error, :invalid_launch} = ScreenCast.authorize(other)
    end
  end
end
