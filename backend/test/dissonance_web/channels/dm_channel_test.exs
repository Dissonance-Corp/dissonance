defmodule DissonanceWeb.DmChannelTest do
  @moduledoc """
  The `dm:<id>` socket: joining, editing, deleting, pinning and typing, with who may do each.
  (Sending between friends is in `dm_friendship_test.exs`; other conversations' messages in
  `message_scope_test.exs`.)
  """
  use DissonanceWeb.ConnCase, async: false

  import Phoenix.ChannelTest, only: [subscribe_and_join: 3, assert_reply: 3, assert_reply: 2, assert_broadcast: 2]
  require Phoenix.ChannelTest

  alias Dissonance.{Accounts, DirectMessaging}
  alias Dissonance.Accounts.User
  alias DissonanceWeb.UserSocket

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp socket_for(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    {:ok, socket} = Phoenix.ChannelTest.connect(UserSocket, %{"token" => token})
    socket
  end

  defp dm_push(s, event, payload), do: Phoenix.ChannelTest.push(s, event, payload)

  setup do
    ana = user("ana")
    bia = user("bia")
    :ok = Dissonance.DataCase.befriend(ana, bia)
    {:ok, conv} = DirectMessaging.open_conversation(ana.id, bia.id)
    {:ok, msg} = DirectMessaging.create_message(conv.id, ana, %{content: "oi"})
    {:ok, _, s} = subscribe_and_join(socket_for(ana), "dm:#{conv.id}", %{})
    %{ana: ana, bia: bia, conv: conv, msg: msg, s: s}
  end

  test "only members join", %{conv: conv} do
    assert {:error, %{reason: "not_a_member"}} = subscribe_and_join(socket_for(user("fora")), "dm:#{conv.id}", %{})
    # No session: the socket itself is refused, so nothing can be joined.
    assert :error = Phoenix.ChannelTest.connect(UserSocket, %{})
  end

  test "the author edits and everyone sees it", %{s: s, msg: msg} do
    ref = dm_push(s, "edit_message", %{"message_id" => msg.id, "content" => "olá"})
    assert_reply ref, :ok
    assert_broadcast "message_edited", %{content: "olá", editedAt: edited}
    assert edited
    assert DirectMessaging.get_message(msg.id).content == "olá"
  end

  test "the other person can't edit or delete my message", %{bia: bia, conv: conv, msg: msg} do
    {:ok, _, s} = subscribe_and_join(socket_for(bia), "dm:#{conv.id}", %{})

    ref = dm_push(s, "edit_message", %{"message_id" => msg.id, "content" => "hack"})
    assert_reply ref, :error, %{reason: "not_author"}
    ref = dm_push(s, "delete_message", %{"message_id" => msg.id})
    assert_reply ref, :error, %{reason: "not_author"}
    assert DirectMessaging.get_message(msg.id).content == "oi"
  end

  test "deleting keeps a placeholder", %{s: s, msg: msg} do
    ref = dm_push(s, "delete_message", %{"message_id" => msg.id})
    assert_reply ref, :ok
    assert_broadcast "message_deleted", %{id: _}
    assert %{deleted: true, content: "[deleted]"} = DirectMessaging.get_message(msg.id)
  end

  test "both people pin and unpin", %{bia: bia, conv: conv, msg: msg} do
    {:ok, _, s} = subscribe_and_join(socket_for(bia), "dm:#{conv.id}", %{})

    ref = dm_push(s, "pin_message", %{"message_id" => msg.id})
    assert_reply ref, :ok
    assert_broadcast "message_pinned", %{pinned: true}
    assert [%{id: id}] = DirectMessaging.list_pinned_messages(conv.id)
    assert id == msg.id

    ref = dm_push(s, "unpin_message", %{"message_id" => msg.id})
    assert_reply ref, :ok
    assert_broadcast "message_unpinned", %{pinned: false}
    assert DirectMessaging.list_pinned_messages(conv.id) == []
  end

  test "unknown or malformed message ids are not found", %{s: s} do
    for event <- ~w(edit_message delete_message pin_message unpin_message) do
      ref = dm_push(s, event, %{"message_id" => "nope", "content" => "x"})
      assert_reply ref, :error, %{reason: "not_found"}
    end
  end

  describe "in an end-to-end encrypted conversation" do
    setup %{ana: ana, bia: bia, conv: conv} do
      device = fn user ->
        {:ok, {_token, session}} = Accounts.create_session(user)
        {:ok, device} = Dissonance.E2ee.register_device(user, session.id, :crypto.strong_rand_bytes(32))
        device
      end

      {ana_pc, bia_pc} = {device.(ana), device.(bia)}

      {:ok, _} =
        Dissonance.E2ee.Conversations.enable(conv.id, ana_pc, %{
          generation: 0,
          epoch: 1,
          group_info: "info",
          welcome: "welcome",
          devices: [bia_pc.id]
        })

      %{ana_pc: ana_pc}
    end

    test "plain text is refused over the socket: an old app cannot write in the clear", %{s: s, conv: conv} do
      ref = dm_push(s, "new_message", %{"content" => "em claro"})
      assert_reply ref, :error, %{reason: "encrypted"}
      # Only the message from before encryption is there.
      assert [%{content: "oi"}] = DirectMessaging.list_messages(conv.id).messages
    end

    test "an encrypted message is not edited in plain text, but is deleted and pinned as before", ctx do
      {:ok, %{event: event}} =
        Dissonance.E2ee.Conversations.append(ctx.conv.id, ctx.ana, ctx.ana_pc, "message", %{generation: 0, epoch: 1, data: "ciphertext"})

      id = event.message_id

      ref = dm_push(ctx.s, "edit_message", %{"message_id" => id, "content" => "em claro"})
      assert_reply ref, :error, %{reason: "encrypted"}

      ref = dm_push(ctx.s, "pin_message", %{"message_id" => id})
      assert_reply ref, :ok
      assert_broadcast "message_pinned", %{id: ^id}

      ref = dm_push(ctx.s, "delete_message", %{"message_id" => id})
      assert_reply ref, :ok
      assert_broadcast "message_deleted", %{id: ^id}
      # The ciphertext is gone from the server, not only hidden.
      assert Repo.get_by!(Dissonance.E2ee.Event, message_id: id).data == nil
    end
  end

  test "typing reaches the others", %{s: s, ana: ana} do
    dm_push(s, "typing_start", %{})
    assert_broadcast "typing", %{userId: id, typing: true}
    assert id == ana.id
    dm_push(s, "typing_stop", %{})
    assert_broadcast "typing", %{typing: false}
  end
end
