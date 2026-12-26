defmodule DissonanceWeb.MessageScopeTest do
  @moduledoc """
  A socket joined to one channel (or DM) acts only on that channel's messages.

  Before, `delete_message`, `pin_message`, reactions and `reply_to_id` took any message id: the
  owner of their own server (every permission there) could delete or pin messages of any other
  server. Here Mallory owns her own server and tries it on a message of Alice's server.
  """
  use ExUnit.Case, async: false

  import Phoenix.ChannelTest
  alias Dissonance.Repo
  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.DirectMessaging
  alias Dissonance.Messaging
  alias Dissonance.Servers
  alias DissonanceWeb.UserSocket

  @endpoint DissonanceWeb.Endpoint

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp socket_for(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = connect(UserSocket, %{"token" => token})
    socket
  end

  defp default_channel(server), do: Repo.get_by!(Channel, server_id: server.id, is_default: true)

  setup do
    :ok = Ecto.Adapters.SQL.Sandbox.checkout(Repo)
    Ecto.Adapters.SQL.Sandbox.mode(Repo, {:shared, self()})

    alice = user("alice")
    mallory = user("mallory")
    {:ok, alice_server} = Servers.create_server(alice, %{name: "Alice's"})
    {:ok, mallory_server} = Servers.create_server(mallory, %{name: "Mallory's"})
    alice_channel = default_channel(alice_server)
    mallory_channel = default_channel(mallory_server)

    {:ok, victim} = Messaging.create_message(%{content: "importante", channel_id: alice_channel.id, author_id: alice.id})

    {:ok, _, mallory_socket} =
      subscribe_and_join(socket_for(mallory), "channel:#{mallory_channel.id}", %{})

    %{alice: alice, mallory: mallory, victim: victim, mallory_socket: mallory_socket, mallory_channel: mallory_channel}
  end

  describe "a message of another server" do
    test "can't be deleted, even by the owner of the server the socket is in", %{mallory_socket: s, victim: victim} do
      ref = push(s, "delete_message", %{"message_id" => victim.id})
      assert_reply ref, :error, %{reason: "not_found"}
      refute Messaging.get_message(victim.id).deleted
    end

    test "can't be pinned or unpinned", %{mallory_socket: s, victim: victim} do
      ref = push(s, "pin_message", %{"message_id" => victim.id})
      assert_reply ref, :error, %{reason: "not_found"}
      refute Messaging.get_message(victim.id).pinned

      ref = push(s, "unpin_message", %{"message_id" => victim.id})
      assert_reply ref, :error, %{reason: "not_found"}
    end

    test "can't get reactions", %{mallory_socket: s, victim: victim} do
      ref = push(s, "add_reaction", %{"message_id" => victim.id, "emoji" => "👍"})
      assert_reply ref, :error, %{reason: "not_found"}
      ref = push(s, "remove_reaction", %{"message_id" => victim.id, "emoji" => "👍"})
      assert_reply ref, :error, %{reason: "not_found"}
    end

    test "can't be quoted in a reply", %{mallory_socket: s, victim: victim} do
      ref = push(s, "new_message", %{"content" => "olha", "reply_to_id" => victim.id})
      assert_reply ref, :error, %{reason: "reply_not_found"}
    end

    test "a malformed id is just not found", %{mallory_socket: s} do
      ref = push(s, "delete_message", %{"message_id" => "not-a-uuid"})
      assert_reply ref, :error, %{reason: "not_found"}
    end
  end

  describe "a message of the joined channel" do
    test "still works: delete, pin, react, reply", %{mallory_socket: s, mallory: mallory, mallory_channel: channel} do
      {:ok, own} = Messaging.create_message(%{content: "meu", channel_id: channel.id, author_id: mallory.id})

      ref = push(s, "pin_message", %{"message_id" => own.id})
      assert_reply ref, :ok
      assert Messaging.get_message(own.id).pinned

      ref = push(s, "add_reaction", %{"message_id" => own.id, "emoji" => "👍"})
      assert_reply ref, :ok

      ref = push(s, "new_message", %{"content" => "resposta", "reply_to_id" => own.id})
      assert_reply ref, :ok, %{id: _}

      ref = push(s, "delete_message", %{"message_id" => own.id})
      assert_reply ref, :ok
      assert Messaging.get_message(own.id).deleted
    end
  end

  describe "pinning in a server" do
    test "needs manage messages: a plain member can't pin or unpin", %{alice: alice, victim: victim} do
      dave = user("dave")
      server = Repo.get!(Dissonance.Servers.Server, Repo.get!(Channel, victim.channel_id).server_id)
      {:ok, _} = Servers.add_member(server, dave)
      {:ok, _, s} = subscribe_and_join(socket_for(dave), "channel:#{victim.channel_id}", %{})

      ref = push(s, "pin_message", %{"message_id" => victim.id})
      assert_reply ref, :error, %{reason: "insufficient_permissions"}
      refute Messaging.get_message(victim.id).pinned

      # The owner can.
      {:ok, _, owner} = subscribe_and_join(socket_for(alice), "channel:#{victim.channel_id}", %{})
      ref = push(owner, "pin_message", %{"message_id" => victim.id})
      assert_reply ref, :ok
      assert Messaging.get_message(victim.id).pinned

      ref = push(s, "unpin_message", %{"message_id" => victim.id})
      assert_reply ref, :error, %{reason: "insufficient_permissions"}
      assert Messaging.get_message(victim.id).pinned
    end
  end

  describe "DMs" do
    test "a message of another conversation can't be pinned or deleted", %{alice: alice, mallory: mallory} do
      bob = user("bob")
      carol = user("carol")
      {:ok, alice_bob} = DirectMessaging.get_or_create_conversation(alice.id, bob.id)
      {:ok, private} = DirectMessaging.create_message(alice_bob.id, alice, %{content: "segredo"})
      {:ok, mallory_carol} = DirectMessaging.get_or_create_conversation(mallory.id, carol.id)

      {:ok, _, s} = subscribe_and_join(socket_for(mallory), "dm:#{mallory_carol.id}", %{})

      ref = push(s, "pin_message", %{"message_id" => private.id})
      assert_reply ref, :error, %{reason: "not_found"}
      refute DirectMessaging.get_message(private.id).pinned

      ref = push(s, "delete_message", %{"message_id" => private.id})
      assert_reply ref, :error, %{reason: "not_found"}
      refute DirectMessaging.get_message(private.id).deleted
    end

    test "pinning in your own conversation still works", %{mallory: mallory} do
      carol = user("carol2")
      {:ok, conv} = DirectMessaging.get_or_create_conversation(mallory.id, carol.id)
      {:ok, msg} = DirectMessaging.create_message(conv.id, carol, %{content: "oi"})
      {:ok, _, s} = subscribe_and_join(socket_for(mallory), "dm:#{conv.id}", %{})

      ref = push(s, "pin_message", %{"message_id" => msg.id})
      assert_reply ref, :ok
      assert DirectMessaging.get_message(msg.id).pinned
    end
  end
end
