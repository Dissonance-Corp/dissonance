defmodule DissonanceWeb.DmChannel do
  @moduledoc """
  Phoenix Channel of a DM conversation, one-to-one or a group (`dm:<conversation_id>`).
  """

  use Phoenix.Channel
  alias Dissonance.DirectMessaging

  @impl true
  def join("dm:" <> conversation_id, _payload, socket) do
    user = socket.assigns[:current_user]

    cond do
      is_nil(user) ->
        {:error, %{reason: "unauthenticated"}}

      not DirectMessaging.member?(conversation_id, user.id) ->
        {:error, %{reason: "not_a_member"}}

      true ->
        # Removed from a group (or left it) with the conversation open: this socket leaves.
        Phoenix.PubSub.subscribe(
          Dissonance.PubSub,
          DissonanceWeb.DmEvents.removal_topic(conversation_id, user.id)
        )

        {:ok, assign(socket, :conversation_id, conversation_id)}
    end
  end

  @impl true
  def handle_info(:removed_from_conversation, socket) do
    push(socket, "removed", %{})
    {:stop, :normal, socket}
  end

  def handle_info(_message, socket), do: {:noreply, socket}

  @impl true
  def handle_in("new_message", payload, socket) do
    if DirectMessaging.can_send?(socket.assigns.conversation_id, socket.assigns.current_user.id) do
      throttled(socket, :message, fn -> send_message(payload, socket) end)
    else
      {:reply, {:error, %{reason: "not_friends"}}, socket}
    end
  end

  def handle_in("edit_message", %{"message_id" => _, "content" => _} = payload, socket),
    do: throttled(socket, :edit, fn -> edit_message(payload, socket) end)

  # The author removes the link previews of their message.
  def handle_in("suppress_embeds", %{"message_id" => msg_id}, socket) do
    case conversation_message(msg_id, socket) do
      %{author_id: author} = msg when author == socket.assigns.current_user.id ->
        {:ok, _} = DirectMessaging.suppress_embeds(msg)
        {:reply, :ok, socket}

      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      _ ->
        {:reply, {:error, %{reason: "not_author"}}, socket}
    end
  end

  def handle_in("delete_message", %{"message_id" => msg_id}, socket) do
    user = socket.assigns.current_user

    case conversation_message(msg_id, socket) do
      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      msg ->
        if msg.author_id != user.id do
          {:reply, {:error, %{reason: "not_author"}}, socket}
        else
          change(msg, "delete", socket)
        end
    end
  end

  def handle_in("pin_message", %{"message_id" => msg_id}, socket) do
    case conversation_message(msg_id, socket) do
      nil -> {:reply, {:error, %{reason: "not_found"}}, socket}
      msg -> change(msg, "pin", socket)
    end
  end

  def handle_in("unpin_message", %{"message_id" => msg_id}, socket) do
    case conversation_message(msg_id, socket) do
      nil -> {:reply, {:error, %{reason: "not_found"}}, socket}
      msg -> change(msg, "unpin", socket)
    end
  end

  def handle_in("typing_start", _payload, socket) do
    user = socket.assigns.current_user

    broadcast_from!(socket, "typing", %{
      userId: user.id,
      displayName: user.display_name,
      typing: true
    })

    # Someone of another instance in it hears it too (docs/federation.md section 10).
    Dissonance.Federation.Typing.local(socket.assigns.conversation_id, user, true)
    {:noreply, socket}
  end

  def handle_in("typing_stop", _payload, socket) do
    user = socket.assigns.current_user

    broadcast_from!(socket, "typing", %{
      userId: user.id,
      displayName: user.display_name,
      typing: false
    })

    Dissonance.Federation.Typing.local(socket.assigns.conversation_id, user, false)
    {:noreply, socket}
  end

  # Clients may push events DMs don't support (e.g. mark_read, add_reaction).
  # Reply with an error instead of crashing the channel process, which would
  # silently kill all realtime updates for the conversation.
  def handle_in(_event, _payload, socket) do
    {:reply, {:error, %{reason: "unsupported"}}, socket}
  end

  # Runs `fun` unless the user hit the per-user limit of `action` (Dissonance.RateLimit).
  defp throttled(socket, action, fun) do
    case Dissonance.RateLimit.check(action, socket.assigns.current_user.id) do
      :ok -> fun.()
      {:error, seconds} -> {:reply, DissonanceWeb.Throttle.socket_error(seconds), socket}
    end
  end

  defp edit_message(%{"message_id" => msg_id, "content" => content}, socket) do
    user = socket.assigns.current_user

    case conversation_message(msg_id, socket) do
      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      msg ->
        if msg.author_id != user.id do
          {:reply, {:error, %{reason: "not_author"}}, socket}
        else
          case DirectMessaging.edit_message(msg, %{content: content}) do
            {:ok, updated} ->
              broadcast!(socket, "message_edited", %{
                id: updated.id,
                content: updated.content,
                images: Dissonance.LinkPreviews.image_links(updated.content),
                editedAt: updated.edited_at
              })

              {:reply, :ok, socket}

            # An encrypted message is edited through the conversation's sequence.
            {:error, :encrypted} ->
              {:reply, {:error, %{reason: "encrypted"}}, socket}

            {:error, cs} ->
              {:reply, {:error, %{reason: format_errors(cs)}}, socket}
          end
        end
    end
  end

  # Deleted, pinned or unpinned, and everyone with the conversation open is told. In one
  # hosted on another instance, that instance decides (docs/federation.md 9.4).
  defp change(msg, action, socket) do
    case Dissonance.Federation.Direct.change_message(msg, socket.assigns.current_user, action) do
      :ok -> {:reply, :ok, socket}
      {:error, reason} -> {:reply, {:error, %{reason: Atom.to_string(reason)}}, socket}
    end
  end

  defp serialize_message(m), do: DissonanceWeb.DmEvents.message(m)

  defp format_errors(cs) do
    Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)
  end

  # The message `msg_id` if it belongs to the joined conversation; nil otherwise. Edit, delete,
  # pin and unpin go through here, so nobody acts on another conversation's messages. A line
  # about the group ("Ana added Bruno") isn't a message to act on: it stays as written.
  defp conversation_message(msg_id, socket) do
    with {:ok, id} <- Ecto.UUID.cast(msg_id),
         %{conversation_id: conversation_id, kind: "default"} = msg <-
           DirectMessaging.get_message(id),
         true <- conversation_id == socket.assigns.conversation_id do
      msg
    else
      _ -> nil
    end
  end

  defp send_message(payload, socket) do
    user = socket.assigns.current_user
    conv_id = socket.assigns.conversation_id
    content = Map.get(payload, "content", "")
    attachments = Map.get(payload, "attachments", [])

    attrs = %{
      content: content,
      attachments: attachments,
      reply_to_id: Map.get(payload, "reply_to_id")
    }

    case DirectMessaging.create_message(conv_id, user, attrs) do
      {:ok, message} ->
        serialized = serialize_message(message)
        broadcast!(socket, "new_message", serialized)

        # The other members, on their own topics and by push.
        DissonanceWeb.DmEvents.message_sent(conv_id, user.id, serialized)

        {:reply, {:ok, %{id: message.id}}, socket}

      # The conversation is end-to-end encrypted: plain text is never accepted in it.
      {:error, :encrypted} ->
        {:reply, {:error, %{reason: "encrypted"}}, socket}

      {:error, cs} ->
        {:reply, {:error, %{reason: format_errors(cs)}}, socket}
    end
  end
end
