defmodule DissonanceWeb.MessageJSON do
  @moduledoc """
  A server channel message as the apps read it: the one shape for the REST routes, the
  socket's `new_message` and the user topic's `new_server_message`. (These were two copies
  of the same code, in `MessagesController` and `ChannelChannel`.)

  Attachment links are signed here (`Dissonance.AttachmentLinks.sign/1`): a private file
  (`/uploads/a/…`) goes out with a link that expires; anything else is unchanged.
  """

  alias Dissonance.AttachmentLinks

  def message(msg) do
    %{
      id: msg.id,
      content: msg.content,
      channelId: msg.channel_id,
      authorId: msg.author_id,
      authorName: msg.author && msg.author.display_name,
      authorAvatar: msg.author && msg.author.avatar_url,
      # A guest from another instance: where they come from (docs/federation.md 7.4).
      authorHome: msg.author && msg.author.home_domain,
      replyToId: msg.reply_to_id,
      editedAt: msg.edited_at,
      # Link previews (Dissonance.LinkPreviews), filled in after the message was saved.
      embeds: msg.embeds || [],
      # Its direct image links, through this server (LinkPreviews.image_links/1).
      images: Dissonance.LinkPreviews.image_links(msg.content),
      deleted: msg.deleted,
      pinned: msg.pinned || false,
      kind: msg.kind || "user",
      # The thread started from this message (Dissonance.Threads), when there is one.
      thread: msg.thread,
      reactions: reactions(msg.reactions),
      attachments: attachments(msg.attachments),
      insertedAt: msg.inserted_at
    }
  end

  defp attachments(list) when is_list(list) do
    Enum.map(list, fn att ->
      %{
        id: att.id,
        url: AttachmentLinks.sign(att.url),
        filename: att.filename,
        size: att.size,
        contentType: att.content_type,
        width: att.width,
        height: att.height,
        # A clip: gone after this (nil for everything else).
        expiresAt: Map.get(att, :expires_at)
      }
    end)
  end

  defp attachments(_), do: []

  defp reactions(list) when is_list(list) do
    list
    |> Enum.group_by(& &1.emoji)
    |> Enum.map(fn {emoji, list} ->
      %{emoji: emoji, count: length(list), userIds: Enum.map(list, & &1.user_id)}
    end)
  end

  defp reactions(_), do: []
end
