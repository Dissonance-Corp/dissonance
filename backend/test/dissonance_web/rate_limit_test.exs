defmodule DissonanceWeb.RateLimitTest do
  @moduledoc """
  Per-user limits and slow mode (`Dissonance.RateLimit`), over the socket and REST, with
  the counters in Redis as in production (or the local fallback when the run has no
  Redis). Not async: it changes the app config.
  """
  use DissonanceWeb.ConnCase, async: false

  # ConnCase imports Phoenix.ConnTest, which has its own connect/2.
  import Phoenix.ChannelTest, except: [connect: 2, connect: 3, push: 3]
  require Phoenix.ChannelTest
  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.{DirectMessaging, Friendships, Messaging, RateLimit, Servers}
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint

  setup do
    before = Application.get_env(:dissonance, RateLimit)

    # Redis as in production when there is one; otherwise the local fallback, which
    # must enforce the same limits.
    Application.put_env(:dissonance, RateLimit,
      redis: Application.get_env(:dissonance, :test_redis_up?, false),
      message: {3, 60_000},
      edit: {2, 60_000},
      reaction: {2, 60_000},
      friend_request: {1, 60_000},
      upload: {100, 60_000},
      server_create: {1, 60_000},
      invite_create: {100, 60_000}
    )

    on_exit(fn -> Application.put_env(:dissonance, RateLimit, before) end)

    alice = user("alice")
    bob = user("bob")
    {:ok, server} = Servers.create_server(alice, %{name: "Limites"})
    {:ok, _} = Servers.add_member(server, bob)
    channel = Repo.get_by!(Channel, server_id: server.id, is_default: true)

    %{alice: alice, bob: bob, server: server, channel: channel}
  end

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp join_as(user, topic) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = Phoenix.ChannelTest.connect(UserSocket, %{"token" => token})
    {:ok, _, socket} = subscribe_and_join(socket, topic, %{})
    socket
  end

  # Plug.Conn has a push/3 too.
  defp ws_push(socket, event, payload), do: Phoenix.ChannelTest.push(socket, event, payload)

  defp authed(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp friends(a, b) do
    {:ok, f} = Friendships.send_request(a, b.id)
    {:ok, _} = Friendships.accept_request(b, f.id)
    {:ok, conv} = DirectMessaging.get_or_create_conversation(a.id, b.id)
    conv
  end

  describe "messages" do
    test "the 4th message in the window is refused with the wait", %{bob: bob, channel: channel} do
      s = join_as(bob, "channel:#{channel.id}")

      for i <- 1..3 do
        ref = ws_push(s, "new_message", %{"content" => "oi #{i}"})
        assert_reply ref, :ok, %{id: _}, 1_000
      end

      ref = ws_push(s, "new_message", %{"content" => "demais"})
      assert_reply ref, :error, %{reason: "rate_limited", retry_after: wait}, 1_000
      assert wait in 1..60
      refute Repo.get_by(Dissonance.Messaging.Message, content: "demais")
    end

    test "channels and DMs share one budget, socket and REST alike", %{conn: conn, alice: alice, bob: bob, channel: channel} do
      conv = friends(alice, bob)
      s = join_as(bob, "channel:#{channel.id}")
      dm = join_as(bob, "dm:#{conv.id}")

      ref = ws_push(s, "new_message", %{"content" => "1"})
      assert_reply ref, :ok, _, 1_000
      ref = ws_push(dm, "new_message", %{"content" => "2"})
      assert_reply ref, :ok, _, 1_000

      conn = conn |> authed(bob) |> post(~p"/api/channels/#{channel.id}/messages", %{content: "3"})
      assert json_response(conn, 201)

      ref = ws_push(dm, "new_message", %{"content" => "4"})
      assert_reply ref, :error, %{reason: "rate_limited"}, 1_000

      conn =
        build_conn() |> authed(bob) |> post(~p"/api/dm/#{conv.id}/messages", %{content: "5"})

      assert %{"error" => "rate_limited", "retry_after" => wait} = json_response(conn, 429)
      assert get_resp_header(conn, "retry-after") == [Integer.to_string(wait)]
    end

    test "one person's limit doesn't touch another's", %{alice: alice, bob: bob, channel: channel} do
      s = join_as(bob, "channel:#{channel.id}")

      for _ <- 1..3, do: assert_reply(ws_push(s, "new_message", %{"content" => "x"}), :ok, _, 1_000)
      assert_reply ws_push(s, "new_message", %{"content" => "x"}), :error, %{reason: "rate_limited"}, 1_000

      a = join_as(alice, "channel:#{channel.id}")
      assert_reply ws_push(a, "new_message", %{"content" => "eu ainda posso"}), :ok, _, 1_000
    end
  end

  describe "slow mode" do
    setup %{channel: channel} do
      channel |> Ecto.Changeset.change(slowmode_seconds: 30) |> Repo.update!()
      :ok
    end

    test "a member waits between messages, socket and REST", %{conn: conn, bob: bob, channel: channel} do
      s = join_as(bob, "channel:#{channel.id}")
      assert_reply ws_push(s, "new_message", %{"content" => "primeira"}), :ok, _, 1_000

      assert_reply ws_push(s, "new_message", %{"content" => "segunda"}), :error, %{reason: "slowmode", retry_after: wait}, 1_000
      assert wait in 25..30

      conn = conn |> authed(bob) |> post(~p"/api/channels/#{channel.id}/messages", %{content: "pelo REST"})
      assert %{"error" => "slowmode"} = json_response(conn, 429)
    end

    test "the owner isn't slowed", %{alice: alice, channel: channel} do
      s = join_as(alice, "channel:#{channel.id}")
      assert_reply ws_push(s, "new_message", %{"content" => "1"}), :ok, _, 1_000
      assert_reply ws_push(s, "new_message", %{"content" => "2"}), :ok, _, 1_000
    end

    test "turning it off applies to sockets already open", %{bob: bob, channel: channel} do
      s = join_as(bob, "channel:#{channel.id}")
      assert_reply ws_push(s, "new_message", %{"content" => "1"}), :ok, _, 1_000

      # Reloaded: the setup's struct still says 0, so a change to 0 would write nothing.
      Repo.get!(Channel, channel.id) |> Ecto.Changeset.change(slowmode_seconds: 0) |> Repo.update!()
      assert_reply ws_push(s, "new_message", %{"content" => "2"}), :ok, _, 1_000
    end
  end

  describe "edits and reactions" do
    test "edits are limited on channel and DM sockets", %{alice: alice, bob: bob, channel: channel} do
      {:ok, msg} = Messaging.create_message(%{content: "v0", channel_id: channel.id, author_id: bob.id})
      s = join_as(bob, "channel:#{channel.id}")

      assert_reply ws_push(s, "edit_message", %{"message_id" => msg.id, "content" => "v1"}), :ok, %{}, 1_000
      assert_reply ws_push(s, "edit_message", %{"message_id" => msg.id, "content" => "v2"}), :ok, %{}, 1_000
      assert_reply ws_push(s, "edit_message", %{"message_id" => msg.id, "content" => "v3"}), :error, %{reason: "rate_limited"}, 1_000
      assert Messaging.get_message(msg.id).content == "v2"

      # The DM socket counts against the same budget.
      conv = friends(alice, bob)
      dm = join_as(bob, "dm:#{conv.id}")
      assert_reply ws_push(dm, "edit_message", %{"message_id" => Ecto.UUID.generate(), "content" => "x"}), :error, %{reason: "rate_limited"}, 1_000
    end

    test "adding and removing reactions count together", %{bob: bob, channel: channel} do
      {:ok, msg} = Messaging.create_message(%{content: "reaja", channel_id: channel.id, author_id: bob.id})
      s = join_as(bob, "channel:#{channel.id}")

      assert_reply ws_push(s, "add_reaction", %{"message_id" => msg.id, "emoji" => "👍"}), :ok, %{}, 1_000
      assert_reply ws_push(s, "remove_reaction", %{"message_id" => msg.id, "emoji" => "👍"}), :ok, %{}, 1_000
      assert_reply ws_push(s, "add_reaction", %{"message_id" => msg.id, "emoji" => "👍"}), :error, %{reason: "rate_limited"}, 1_000
    end
  end

  describe "REST actions" do
    test "friend requests", %{conn: conn, alice: alice} do
      carol = user("carol")
      dani = user("dani")

      conn1 = conn |> authed(alice) |> post(~p"/api/friends/requests", %{target: carol.id})
      assert conn1.status in 200..201

      conn2 = build_conn() |> authed(alice) |> post(~p"/api/friends/requests", %{target: dani.id})
      assert %{"error" => "rate_limited"} = json_response(conn2, 429)
      refute Friendships.friends?(alice.id, dani.id)
    end

    test "creating servers", %{conn: conn, bob: bob} do
      conn1 = conn |> authed(bob) |> post(~p"/api/servers", %{name: "Um"})
      assert json_response(conn1, 201)

      conn2 = build_conn() |> authed(bob) |> post(~p"/api/servers", %{name: "Dois"})
      assert %{"error" => "rate_limited"} = json_response(conn2, 429)
    end
  end

  describe "storage" do
    @tag :redis
    test "counters are in Redis, so a restart (empty local table) keeps them" do
      key = {:test, System.unique_integer([:positive])}
      storage = RateLimit.storage()

      assert {:allow, _} = PlugAttack.Rule.throttle(key, limit: 1, period: 60_000, storage: storage)
      :ets.delete_all_objects(Dissonance.RateLimit.Ets)
      assert {:block, _} = PlugAttack.Rule.throttle(key, limit: 1, period: 60_000, storage: storage)
    end

    test "read/write and sliding counters round-trip" do
      {mod, name} = RateLimit.storage()
      now = System.system_time(:millisecond)
      key = {:test, System.unique_integer([:positive])}

      assert mod.read(name, key, now) == :error
      :ok = mod.write(name, key, %{until: 42}, now + 60_000)
      assert mod.read(name, key, now) == {:ok, %{until: 42}}

      sliding = {:sliding, key}
      # Distinct times: the local fallback keys each entry by its time.
      :ok = mod.write_sliding_counter(name, sliding, now, now + 60_000)
      :ok = mod.write_sliding_counter(name, sliding, now + 1, now + 60_000)
      assert mod.read_sliding_counter(name, sliding, now) == 2
      assert mod.read_sliding_counter(name, sliding, now + 60_001) == 0
    end

    test "without Redis the local table takes over" do
      Application.put_env(:dissonance, RateLimit, Keyword.put(Application.get_env(:dissonance, RateLimit), :redis, false))
      key = {:test, System.unique_integer([:positive])}
      storage = RateLimit.storage()

      assert {:allow, _} = PlugAttack.Rule.throttle(key, limit: 1, period: 60_000, storage: storage)
      assert {:block, _} = PlugAttack.Rule.throttle(key, limit: 1, period: 60_000, storage: storage)
    end
  end
end
