defmodule Dissonance.DirectMessagingTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging

  defp insert_user(overrides \\ %{}) do
    attrs =
      %{
        email: "user_#{System.unique_integer([:positive])}@example.com",
        google_sub: "sub_#{System.unique_integer([:positive])}",
        display_name: "User #{System.unique_integer([:positive])}"
      }
      |> Map.merge(overrides)

    %User{}
    |> User.changeset(attrs)
    |> Repo.insert!()
  end

  describe "conversations" do
    test "get_or_create_conversation/2 returns existing or creates new conversation" do
      u1 = insert_user()
      u2 = insert_user()

      assert {:ok, conv1} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)
      assert {:ok, conv2} = DirectMessaging.get_or_create_conversation(u2.id, u1.id)
      assert conv1.id == conv2.id
      assert DirectMessaging.member?(conv1.id, u1.id)
      assert DirectMessaging.member?(conv1.id, u2.id)
    end

    test "cannot create conversation with self" do
      u1 = insert_user()
      assert {:error, :cannot_message_self} = DirectMessaging.get_or_create_conversation(u1.id, u1.id)
    end

    test "list_conversations/1 lists conversations for a user" do
      u1 = insert_user()
      u2 = insert_user(%{display_name: "Bob"})

      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)
      {:ok, _} = DirectMessaging.create_message(conv.id, u1, %{content: "Hello Bob!"})

      convs = DirectMessaging.list_conversations(u1)
      assert length(convs) == 1
      assert hd(convs).recipient.displayName == "Bob"
      assert hd(convs).lastMessage.content == "Hello Bob!"
    end

    test "list_conversations/1 says when the other person last wrote" do
      u1 = insert_user()
      u2 = insert_user()
      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)
      {:ok, mine} = DirectMessaging.create_message(conv.id, u1, %{content: "oi"})

      assert [%{lastReceivedAt: nil}] = DirectMessaging.list_conversations(u1)
      assert [%{lastReceivedAt: at}] = DirectMessaging.list_conversations(u2)
      assert at == mine.inserted_at

      {:ok, theirs} = DirectMessaging.create_message(conv.id, u2, %{content: "oi!"})
      {:ok, _} = DirectMessaging.create_message(conv.id, u1, %{content: "tudo bem?"})
      assert [%{lastReceivedAt: at}] = DirectMessaging.list_conversations(u1)
      assert at == theirs.inserted_at

      {:ok, _} = DirectMessaging.soft_delete_message(theirs)
      assert [%{lastReceivedAt: nil}] = DirectMessaging.list_conversations(u1)
    end
  end

  describe "messages" do
    test "create, list, edit, soft-delete direct messages" do
      u1 = insert_user()
      u2 = insert_user()

      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)

      assert {:ok, msg} = DirectMessaging.create_message(conv.id, u1, %{content: "Hey there"})
      assert msg.content == "Hey there"

      res = DirectMessaging.list_messages(conv.id)
      assert length(res.messages) == 1

      assert {:ok, updated} = DirectMessaging.edit_message(msg, %{content: "Edited hey"})
      assert updated.content == "Edited hey"
      assert updated.edited_at != nil

      assert {:ok, deleted} = DirectMessaging.soft_delete_message(updated)
      assert deleted.deleted == true
      assert deleted.content == "[deleted]"
    end
  end

  describe "replies" do
    test "a message can reply to another message of the same conversation" do
      u1 = insert_user()
      u2 = insert_user()
      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)
      {:ok, original} = DirectMessaging.create_message(conv.id, u1, %{content: "Lunch?"})

      assert {:ok, reply} = DirectMessaging.create_message(conv.id, u2, %{content: "Sure", reply_to_id: original.id})
      assert reply.reply_to_id == original.id
    end

    test "a reply cannot point at a message of another conversation" do
      u1 = insert_user()
      u2 = insert_user()
      u3 = insert_user()
      {:ok, theirs} = DirectMessaging.get_or_create_conversation(u2.id, u3.id)
      {:ok, private} = DirectMessaging.create_message(theirs.id, u2, %{content: "secret"})
      {:ok, mine} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)

      assert {:error, cs} = DirectMessaging.create_message(mine.id, u1, %{content: "hi", reply_to_id: private.id})
      assert %{reply_to_id: [_]} = Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)
    end

    test "a reply to a message that doesn't exist is refused" do
      u1 = insert_user()
      u2 = insert_user()
      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)

      assert {:error, cs} = DirectMessaging.create_message(conv.id, u1, %{content: "hi", reply_to_id: Ecto.UUID.generate()})
      assert %{reply_to_id: [_]} = Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)
    end

    test "deleting the original keeps the reply, without its link" do
      u1 = insert_user()
      u2 = insert_user()
      {:ok, conv} = DirectMessaging.get_or_create_conversation(u1.id, u2.id)
      {:ok, original} = DirectMessaging.create_message(conv.id, u1, %{content: "Lunch?"})
      {:ok, reply} = DirectMessaging.create_message(conv.id, u2, %{content: "Sure", reply_to_id: original.id})

      Repo.delete!(original)
      assert Repo.reload!(reply).reply_to_id == nil
    end
  end
end
