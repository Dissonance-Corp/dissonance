defmodule DissonanceWeb.MemberRemovedTest do
  @moduledoc """
  Losing access takes effect on the live connections, not only on the next request.

  Before, membership was checked only when a channel was joined and the session only when the
  socket connected: someone kicked or banned kept reading and writing in the channels they had
  open, and a revoked or logged-out session kept its websocket.
  """
  use ExUnit.Case, async: false

  import Phoenix.ChannelTest
  alias Dissonance.Repo
  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.Servers
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint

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

  defp socket_for(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = connect(UserSocket, %{"token" => token})
    {socket, token}
  end

  defp open_channel(user, channel) do
    {socket, _token} = socket_for(user)
    {:ok, _, joined} = subscribe_and_join(socket, "channel:#{channel.id}", %{})
    # Joined from the test process: the channel's exit would take the test down with it.
    Process.unlink(joined.channel_pid)
    Process.monitor(joined.channel_pid)
    joined
  end

  setup do
    :ok = Ecto.Adapters.SQL.Sandbox.checkout(Repo)
    Ecto.Adapters.SQL.Sandbox.mode(Repo, {:shared, self()})

    alice = user("alice")
    bob = user("bob")
    carla = user("carla")
    {:ok, server} = Servers.create_server(alice, %{name: "Alice's"})
    {:ok, _} = Servers.add_member(server, bob)
    {:ok, _} = Servers.add_member(server, carla)
    channel = Repo.get_by!(Channel, server_id: server.id, is_default: true)

    %{alice: alice, bob: bob, carla: carla, server: server, channel: channel}
  end

  describe "leaving a server" do
    for {action, reason} <- [{:kick_member, "kicked"}, {:ban_member, "banned"}] do
      test "#{action} closes their open channels and tells their apps", ctx do
        bob_socket = open_channel(ctx.bob, ctx.channel)
        carla_socket = open_channel(ctx.carla, ctx.channel)
        @endpoint.subscribe("user:#{ctx.bob.id}")

        owner = Servers.get_membership(ctx.server, ctx.alice)
        bob = Servers.get_membership(ctx.server, ctx.bob)
        assert {:ok, _} = apply(Servers, unquote(action), [bob, owner])

        bob_pid = bob_socket.channel_pid
        assert_receive {:DOWN, _, :process, ^bob_pid, {:shutdown, :member_removed}}

        server_id = ctx.server.id
        reason = unquote(reason)

        assert_receive %Phoenix.Socket.Broadcast{
          event: "server_removed",
          payload: %{serverId: ^server_id, serverName: "Alice's", reason: ^reason}
        }

        # Everyone else stays.
        assert Process.alive?(carla_socket.channel_pid)
      end
    end

    test "leaving on their own closes their channels too", ctx do
      bob_socket = open_channel(ctx.bob, ctx.channel)
      assert {:ok, _} = Servers.remove_member(ctx.server, ctx.bob)

      bob_pid = bob_socket.channel_pid
      assert_receive {:DOWN, _, :process, ^bob_pid, {:shutdown, :member_removed}}
    end

    test "a refused kick changes nothing", ctx do
      bob_socket = open_channel(ctx.bob, ctx.channel)
      bob = Servers.get_membership(ctx.server, ctx.bob)
      carla = Servers.get_membership(ctx.server, ctx.carla)

      assert {:error, _} = Servers.kick_member(bob, carla)
      refute_receive {:DOWN, _, :process, _, _}, 100
      assert Process.alive?(bob_socket.channel_pid)
    end

    test "deleting the server tells every member but the owner, with its name", ctx do
      bob_topic = "user:#{ctx.bob.id}"
      alice_topic = "user:#{ctx.alice.id}"
      DissonanceWeb.Endpoint.subscribe(bob_topic)
      DissonanceWeb.Endpoint.subscribe(alice_topic)
      server_id = ctx.server.id

      assert {:ok, _} = Servers.delete_server(ctx.server)

      assert_receive %Phoenix.Socket.Broadcast{
        topic: ^bob_topic,
        event: "server_removed",
        payload: %{serverId: ^server_id, serverName: "Alice's", reason: "deleted"}
      }

      refute_receive %Phoenix.Socket.Broadcast{topic: ^alice_topic, event: "server_removed"}, 100
    end
  end

  describe "ending a session" do
    test "the socket is named after its session" do
      bob = user("bob")
      {socket, token} = socket_for(bob)
      assert UserSocket.id(socket) == Accounts.session_socket_id(token)
    end

    test "logging out disconnects that session's socket, not the others" do
      bob = user("bob")
      {_, token} = socket_for(bob)
      {_, other} = socket_for(bob)
      # The socket subscribes to its own id when it connects (here the test process is the
      # transport, so it gets what the real websocket would).

      Accounts.delete_session(token)

      this = Accounts.session_socket_id(token)
      assert_receive %Phoenix.Socket.Broadcast{topic: ^this, event: "disconnect"}
      that = Accounts.session_socket_id(other)
      refute_receive %Phoenix.Socket.Broadcast{topic: ^that, event: "disconnect"}, 100
    end

    test "revoking access disconnects every socket of the user" do
      bob = user("bob")
      {_, one} = socket_for(bob)
      {_, two} = socket_for(bob)
      Accounts.revoke_access(bob)

      for t <- [one, two] do
        id = Accounts.session_socket_id(t)
        assert_receive %Phoenix.Socket.Broadcast{topic: ^id, event: "disconnect"}
      end

      assert {:error, _} = Accounts.get_user_by_session_token(one)
    end
  end

  test "voice tokens last ten minutes" do
    token = Dissonance.Voice.generate_livekit_token("room", user("bob"))
    [_, payload, _] = String.split(token, ".")
    claims = payload |> Base.url_decode64!(padding: false) |> Jason.decode!()
    assert (claims["exp"] - System.system_time(:second)) in 595..600
  end
end
