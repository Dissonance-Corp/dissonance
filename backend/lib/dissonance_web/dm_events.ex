defmodule DissonanceWeb.DmEvents do
  @moduledoc """
  What a DM conversation tells the apps, in one place for the REST controller and the
  socket (`DmController`, `DmChannel`): how a message is serialized, and who hears what.

    * `dm:<id>`: `new_message` and the rest, to who has the conversation open.
    * `user:<id>`, each person's own topic:
      * `new_dm` / `new_group_dm`: a message arrived (unread marks, toasts). Groups have
        their own event so apps from before groups, which don't list them, don't count
        unread messages for a conversation they can't show.
      * `conversation_created`: you are in a new conversation (opened, or added to a group).
      * `conversation_updated`: a group you are in changed (name, icon, people, owner).
      * `conversation_removed`: you are no longer in the group (removed, or you left).
  """

  alias Dissonance.DirectMessaging
  alias DissonanceWeb.Endpoint

  @doc "A message as the apps read it."
  def message(m) do
    %{
      id: m.id,
      # An encrypted message has no text here: a fixed line for apps from before
      # encryption, which the others ignore (`encrypted`) to decrypt the real one.
      content: DirectMessaging.shown_content(m),
      encrypted: m.encrypted || false,
      conversationId: m.conversation_id,
      authorId: m.author_id,
      authorName: m.author && m.author.display_name,
      authorAvatar: m.author && m.author.avatar_url,
      attachments:
        Enum.map(m.attachments || [], fn att ->
          att
          |> Dissonance.DirectMessaging.DirectMessage.clean_attachment()
          # Private files go out with a link that expires (Dissonance.AttachmentLinks).
          |> Map.update("url", nil, &Dissonance.AttachmentLinks.sign/1)
        end),
      replyToId: m.reply_to_id,
      editedAt: m.edited_at,
      # Link previews (Dissonance.LinkPreviews), filled in after the message was saved.
      embeds: m.embeds || [],
      # Its direct image links, through this server (LinkPreviews.image_links/1); none for an
      # encrypted message, whose text the server doesn't have.
      images: Dissonance.LinkPreviews.image_links(m.content),
      deleted: m.deleted,
      pinned: m.pinned || false,
      # "default", or a line about the group (`meta` says who or what).
      kind: m.kind || "default",
      meta: m.meta || %{},
      insertedAt: m.inserted_at
    }
  end

  @doc """
  A message was sent (`serialized`, already broadcast on `dm:<id>` by the caller): tells
  the other members on their own topics and by push. In a group, not who blocked the author.
  """
  def message_sent(conversation_id, author_id, serialized) do
    %{kind: kind, recipients: recipients, group: group} =
      DirectMessaging.delivery(conversation_id, author_id)

    event = if kind == "group", do: "new_group_dm", else: "new_dm"

    Enum.each(recipients, fn id ->
      Endpoint.broadcast("user:#{id}", event, %{
        conversationId: conversation_id,
        message: serialized
      })
    end)

    Dissonance.Push.notify_dm(recipients, conversation_id, for_push(serialized), group)
  end

  # A notification of an encrypted message says who wrote, never what: the line for old
  # apps is not its text.
  defp for_push(%{encrypted: true} = serialized), do: %{serialized | content: nil, attachments: []}
  defp for_push(serialized), do: serialized

  @doc "A line about the group (\"Ana added Bruno\") shows for who has it open. No unread, no push."
  def system_line(_conversation_id, nil), do: :ok

  def system_line(conversation_id, line) do
    Endpoint.broadcast("dm:#{conversation_id}", "new_message", message(line))
  end

  @doc """
  The line a call left (`Dissonance.DmCalls`): for who has the conversation open, and for both
  people's conversation lists (`call_line` on `user:<id>`: no unread mark, no push; the ringing
  already told them).
  """
  def call_line(conversation_id, line) do
    serialized = message(line)
    Endpoint.broadcast("dm:#{conversation_id}", "new_message", serialized)

    conversation_id
    |> DirectMessaging.list_member_ids()
    |> Enum.each(
      &Endpoint.broadcast("user:#{&1}", "call_line", %{
        conversationId: conversation_id,
        message: serialized
      })
    )
  end

  @doc "These people are in a conversation they weren't in before."
  def created(user_ids, conversation_id) do
    Enum.each(
      user_ids,
      &Endpoint.broadcast("user:#{&1}", "conversation_created", %{
        conversation_id: conversation_id
      })
    )
  end

  @doc "The group changed for the people in it."
  def updated(conversation_id) do
    conversation_id
    |> DirectMessaging.list_member_ids()
    |> Enum.each(
      &Endpoint.broadcast("user:#{&1}", "conversation_updated", %{
        conversation_id: conversation_id
      })
    )
  end

  @doc """
  `user_id` is out of the group: their apps drop it, and their sockets joined to
  `dm:<id>` leave (`DmChannel` listens on `removal_topic/2`), so nothing more reaches them.
  """
  def removed(user_id, conversation_id) do
    Endpoint.broadcast("user:#{user_id}", "conversation_removed", %{
      conversation_id: conversation_id
    })

    Phoenix.PubSub.broadcast(
      Dissonance.PubSub,
      removal_topic(conversation_id, user_id),
      :removed_from_conversation
    )
  end

  @doc "Where a joined socket hears that its user left the conversation."
  def removal_topic(conversation_id, user_id), do: "dm_member:#{conversation_id}:#{user_id}"
end
