defmodule DissonanceWeb.ChannelChannel do
  @moduledoc """
  Phoenix Channel for a text channel (`channel:<channel_id>`).

  Events (client → server):
    new_message     %{content, reply_to_id?}
    edit_message    %{message_id, content}
    delete_message  %{message_id}
    add_reaction    %{message_id, emoji}
    remove_reaction %{message_id, emoji}
    typing_start    %{}
    typing_stop     %{}
    mark_read       %{message_id}

  Events (server → client):
    new_message      serialized message map
    message_edited   %{id, content, edited_at}
    message_deleted  %{id}
    reaction_added   %{message_id, emoji, user_id, count}
    reaction_removed %{message_id, emoji, user_id, count}
    typing           %{user_id, display_name, typing}
  """

  use Phoenix.Channel
  require Logger

  alias Dissonance.{Channels, Servers, Messaging}
  alias Dissonance.Servers.Permissions

  # ---------------------------------------------------------------------------
  # join/3 — authenticate and authorize
  # ---------------------------------------------------------------------------

  @impl true
  def join("channel:" <> channel_id, _payload, socket) do
    user = socket.assigns[:current_user]

    if is_nil(user) do
      Logger.warning("[ChannelChannel] Join rejected: unauthenticated channel_id=#{channel_id}")
      {:error, %{reason: "unauthenticated"}}
    else
      case Channels.get_channel_with_server(channel_id) do
        nil ->
          Logger.warning("[ChannelChannel] Join rejected: channel not found channel_id=#{channel_id}")
          {:error, %{reason: "channel_not_found"}}

        channel ->
          server = channel.server
          membership = Servers.get_membership(server, user)

          if is_nil(membership) do
            Logger.warning("[ChannelChannel] Join rejected: not a member channel_id=#{channel_id} user_id=#{user.id}")
            {:error, %{reason: "not_a_member"}}
          else
            socket =
              socket
              |> assign(:channel_id, channel_id)
              |> assign(:channel, channel)
              |> assign(:server, server)
              |> assign(:membership, membership)

            # Kicked, banned or gone: the channel closes for them (handle_info below).
            Phoenix.PubSub.subscribe(Dissonance.PubSub, Dissonance.ServerEvents.members_topic(server.id))

            read_state = Messaging.get_read_state(channel_id, user.id)
            last_read_id = read_state && read_state.last_read_message_id

            Logger.info("[ChannelChannel] User joined channel_id=#{channel_id} user_id=#{user.id}")
            {:ok, %{last_read_message_id: last_read_id}, socket}
          end
      end
    end
  end

  # ---------------------------------------------------------------------------
  # Leaving the server
  # ---------------------------------------------------------------------------

  # The member was kicked or banned, or left: the channel closes (`phx_close`, which the apps
  # don't rejoin). Their membership was only checked at join, so without this they would keep
  # reading and writing here.
  @impl true
  def handle_info({:member_removed, user_id}, socket) do
    if user_id == to_string(socket.assigns.current_user.id) do
      Logger.info("[ChannelChannel] Closing: member left the server channel_id=#{socket.assigns.channel_id} user_id=#{user_id}")
      {:stop, {:shutdown, :member_removed}, socket}
    else
      {:noreply, socket}
    end
  end

  # ---------------------------------------------------------------------------
  # new_message
  # ---------------------------------------------------------------------------

  @impl true
  def handle_in("new_message", _payload, %{assigns: %{channel: %{type: "polls"}}} = socket) do
    # A polls channel only lists polls; it has no chat.
    {:reply, {:error, %{reason: "channel_does_not_accept_messages"}}, socket}
  end

  def handle_in("new_message", payload, socket) do
    user = socket.assigns.current_user
    membership = socket.assigns.membership
    channel_id = socket.assigns.channel_id
    attachments = Map.get(payload, "attachments", [])

    Logger.info("[ChannelChannel] new_message received channel_id=#{channel_id} user_id=#{user.id} attachments_count=#{length(attachments)}")

    reply_to_id = Map.get(payload, "reply_to_id")

    cond do
      not can_send?(membership, socket.assigns.server) ->
        Logger.warning("[ChannelChannel] new_message rejected: insufficient permissions channel_id=#{channel_id} user_id=#{user.id}")
        {:reply, {:error, %{reason: "insufficient_permissions"}}, socket}

      # A reply quotes a message of this channel, never one from elsewhere.
      reply_to_id not in [nil, ""] and is_nil(channel_message(reply_to_id, socket)) ->
        {:reply, {:error, %{reason: "reply_not_found"}}, socket}

      # A moderator timed them out (read fresh: it can start after they joined).
      (until = Servers.timed_out_until(socket.assigns.server.id, user.id)) != nil ->
        {:reply, {:error, %{reason: "timed_out", until: until}}, socket}

      # A clip of a live, in a server whose plan has none (the plan is read now: the
      # socket's server is from when they joined the channel).
      (refusal = Dissonance.Plans.check_clips(socket.assigns.server.id, attachments)) != :ok ->
        {:error, {:plan_limit, key, max}} = refusal
        {:reply, {:error, Map.put(DissonanceWeb.PlanLimit.body(key, max), :reason, "plan_limit")}, socket}

      # Per-user message limit and the channel's slow mode.
      (gate = Dissonance.RateLimit.check_channel_message(user.id, channel_id, membership, socket.assigns.server)) != :ok ->
        {:error, reason, seconds} = gate
        {:reply, DissonanceWeb.Throttle.socket_error(seconds, reason), socket}

      true ->
        attrs = %{
          content: Map.get(payload, "content", ""),
          channel_id: channel_id,
          author_id: user.id,
          reply_to_id: reply_to_id,
          attachments: attachments
        }

        case Messaging.create_message(attrs) do
          {:ok, message} ->
            Logger.info("[ChannelChannel] Message created msg_id=#{message.id} channel_id=#{channel_id} attachments=#{length(message.attachments || [])}")
            serialized = serialize_message(message)
            broadcast!(socket, "new_message", serialized)

            # Notify other members of this server via their personal user channel
            server = socket.assigns.server
            channel = socket.assigns.channel
            server_id = server.id
            author_id = user.id

            # Users who silenced the channel, or chose "none" (or "mentions" and are not
            # mentioned), are not notified.
            audience =
              Dissonance.Threads.base_recipients(channel, author_id, message.content)
              # Nobody hears from someone they blocked.
              |> Dissonance.Blocks.without_blockers(author_id)

            member_user_ids = Dissonance.FocusMode.notify_recipients(audience, channel_id, message.content)

            # Mentions and replies also go to the inbox (named ones even where silenced).
            Dissonance.Inbox.channel_message(audience, member_user_ids, server, channel, message, serialized)

            # Mention, reply or plain message: each person's apps pick the sound.
            notices = Dissonance.MessageNotices.flags(member_user_ids, message)

            Enum.each(member_user_ids, fn member_id ->
              payload = %{
                serverId: server_id,
                channelId: channel_id,
                channelName: channel.name,
                # A thread's message: the text channel it hangs off (nil elsewhere).
                parentChannelId: channel.parent_channel_id,
                serverName: server.name,
                message: serialized
              }

              DissonanceWeb.Endpoint.broadcast(
                "user:#{member_id}",
                "new_server_message",
                Map.merge(payload, Dissonance.MessageNotices.for_user(notices, member_id))
              )
            end)

            Dissonance.Push.notify_channel(member_user_ids, server, channel, serialized)

            {:reply, {:ok, %{id: message.id}}, socket}

          {:error, changeset} ->
            errors = format_errors(changeset)
            Logger.error("[ChannelChannel] Message creation failed errors=#{inspect(errors)} channel_id=#{channel_id}")
            {:reply, {:error, %{reason: errors}}, socket}
        end
    end
  end

  # ---------------------------------------------------------------------------
  # edit_message
  # ---------------------------------------------------------------------------

  def handle_in("edit_message", %{"message_id" => _, "content" => _} = payload, socket),
    do: throttled(socket, :edit, fn -> unless_timed_out(socket, fn -> edit_message(payload, socket) end) end)

  # ---------------------------------------------------------------------------
  # delete_message
  # ---------------------------------------------------------------------------

  # The author removes the link previews of their message.
  def handle_in("suppress_embeds", %{"message_id" => msg_id}, socket) do
    case channel_message(msg_id, socket) do
      %{author_id: author} = msg when author == socket.assigns.current_user.id ->
        {:ok, _} = Messaging.suppress_embeds(msg)
        {:reply, :ok, socket}

      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      _ ->
        {:reply, {:error, %{reason: "not_author"}}, socket}
    end
  end

  def handle_in("delete_message", %{"message_id" => msg_id}, socket) do
    user = socket.assigns.current_user
    membership = socket.assigns.membership

    case channel_message(msg_id, socket) do
      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      msg ->
        can_delete =
          msg.author_id == user.id or
            Servers.has_permission?(membership, Permissions.delete_messages())

        if can_delete do
          {:ok, _} = Messaging.soft_delete_message(msg)
          if msg.author_id != user.id, do: record_team(socket, "team.message.delete", msg)
          broadcast!(socket, "message_deleted", %{id: msg_id})
          {:reply, :ok, socket}
        else
          {:reply, {:error, %{reason: "insufficient_permissions"}}, socket}
        end
    end
  end

  # ---------------------------------------------------------------------------
  # add_reaction / remove_reaction
  # ---------------------------------------------------------------------------

  def handle_in("add_reaction", %{"message_id" => _, "emoji" => _} = payload, socket),
    do: throttled(socket, :reaction, fn -> unless_timed_out(socket, fn -> add_reaction(payload, socket) end) end)

  def handle_in("remove_reaction", %{"message_id" => _, "emoji" => _} = payload, socket),
    do: throttled(socket, :reaction, fn -> remove_reaction(payload, socket) end)

  # ---------------------------------------------------------------------------
  # pin_message / unpin_message
  # ---------------------------------------------------------------------------

  def handle_in("pin_message", %{"message_id" => msg_id}, socket) do
    case can_pin?(socket) && channel_message(msg_id, socket) do
      false ->
        {:reply, {:error, %{reason: "insufficient_permissions"}}, socket}

      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      msg ->
        {:ok, updated} = Messaging.pin_message(msg)
        record_team(socket, "team.message.pin", msg)
        broadcast!(socket, "message_pinned", %{id: updated.id, pinned: true})
        {:reply, :ok, socket}
    end
  end

  def handle_in("unpin_message", %{"message_id" => msg_id}, socket) do
    case can_pin?(socket) && channel_message(msg_id, socket) do
      false ->
        {:reply, {:error, %{reason: "insufficient_permissions"}}, socket}

      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      msg ->
        {:ok, updated} = Messaging.unpin_message(msg)
        record_team(socket, "team.message.unpin", msg)
        broadcast!(socket, "message_unpinned", %{id: updated.id, pinned: false})
        {:reply, :ok, socket}
    end
  end

  # ---------------------------------------------------------------------------
  # typing indicators (ephemeral, not persisted)
  # ---------------------------------------------------------------------------

  # A platform admin inside hidden never shows as typing (it would give them away).
  def handle_in("typing_" <> _, _payload, %{assigns: %{membership: %{hidden: true}}} = socket),
    do: {:noreply, socket}

  def handle_in("typing_start", _payload, socket) do
    user = socket.assigns.current_user
    broadcast_from!(socket, "typing", %{userId: user.id, displayName: user.display_name, typing: true})
    {:noreply, socket}
  end

  def handle_in("typing_stop", _payload, socket) do
    user = socket.assigns.current_user
    broadcast_from!(socket, "typing", %{userId: user.id, displayName: user.display_name, typing: false})
    {:noreply, socket}
  end

  # ---------------------------------------------------------------------------
  # mark_read
  # ---------------------------------------------------------------------------

  def handle_in("mark_read", %{"message_id" => message_id}, socket) do
    user = socket.assigns.current_user
    channel_id = socket.assigns.channel_id

    case Ecto.UUID.cast(message_id) do
      {:ok, valid_id} ->
        Messaging.mark_read(channel_id, user.id, valid_id)

      _ ->
        :ok
    end

    {:reply, :ok, socket}
  end

  # ---------------------------------------------------------------------------
  # voice events
  # ---------------------------------------------------------------------------

  def handle_in("voice_join", payload, socket) do
    user = socket.assigns.current_user
    broadcast!(socket, "voice_user_joined", %{
      userId: user.id,
      displayName: user.display_name,
      avatarUrl: user.avatar_url,
      muted: Map.get(payload, "muted", false),
      deafened: Map.get(payload, "deafened", false),
      video: Map.get(payload, "video", false),
      screenShare: Map.get(payload, "screenShare", false)
    })
    {:reply, :ok, socket}
  end

  def handle_in("voice_leave", _payload, socket) do
    user = socket.assigns.current_user
    broadcast!(socket, "voice_user_left", %{userId: user.id})
    {:reply, :ok, socket}
  end

  def handle_in("voice_state", payload, socket) do
    user = socket.assigns.current_user
    broadcast!(socket, "voice_state_updated", %{
      userId: user.id,
      muted: Map.get(payload, "muted"),
      deafened: Map.get(payload, "deafened"),
      video: Map.get(payload, "video"),
      screenShare: Map.get(payload, "screenShare"),
      speaking: Map.get(payload, "speaking")
    })
    {:reply, :ok, socket}
  end

  # ---------------------------------------------------------------------------
  # Private helpers
  # ---------------------------------------------------------------------------

  # Runs `fun` unless a moderator timed the user out in this server.
  defp unless_timed_out(socket, fun) do
    case Servers.timed_out_until(socket.assigns.server.id, socket.assigns.current_user.id) do
      nil -> fun.()
      until -> {:reply, {:error, %{reason: "timed_out", until: until}}, socket}
    end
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

    case channel_message(msg_id, socket) do
      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      msg ->
        if msg.author_id != user.id or msg.kind != "user" do
          {:reply, {:error, %{reason: "not_author"}}, socket}
        else
          case Messaging.edit_message(msg, %{content: content}) do
            {:ok, updated} ->
              broadcast!(socket, "message_edited", %{
                id: updated.id,
                content: updated.content,
                images: Dissonance.LinkPreviews.image_links(updated.content),
                editedAt: updated.edited_at
              })
              {:reply, :ok, socket}

            {:error, cs} ->
              {:reply, {:error, %{reason: format_errors(cs)}}, socket}
          end
        end
    end
  end

  defp add_reaction(%{"message_id" => msg_id, "emoji" => emoji}, socket) do
    user = socket.assigns.current_user

    case channel_message(msg_id, socket) && Messaging.add_reaction(msg_id, user.id, emoji) do
      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      {:ok, count} ->
        broadcast!(socket, "reaction_added", %{
          messageId: msg_id, emoji: emoji, userId: user.id, count: count
        })
        {:reply, :ok, socket}

      {:error, :already_reacted} ->
        {:reply, {:error, %{reason: "already_reacted"}}, socket}

      {:error, _} ->
        {:reply, {:error, %{reason: "failed"}}, socket}
    end
  end

  defp remove_reaction(%{"message_id" => msg_id, "emoji" => emoji}, socket) do
    user = socket.assigns.current_user

    case channel_message(msg_id, socket) && Messaging.remove_reaction(msg_id, user.id, emoji) do
      nil ->
        {:reply, {:error, %{reason: "not_found"}}, socket}

      {:ok, count} ->
        broadcast!(socket, "reaction_removed", %{
          messageId: msg_id, emoji: emoji, userId: user.id, count: count
        })
        {:reply, :ok, socket}

      {:error, _} ->
        {:reply, {:error, %{reason: "not_found"}}, socket}
    end
  end

  defp can_send?(membership, server) do
    server.owner_id == membership.user_id or
      Servers.has_permission?(membership, Permissions.send_messages())
  end

  defp serialize_message(msg), do: DissonanceWeb.MessageJSON.message(msg)

  defp format_errors(cs) do
    Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)
  end
  # Pinning and unpinning in a server: the owner, or whoever may manage messages (the
  # `delete_messages` bit, "manage messages" in the role editor). DMs stay open to both people.
  defp can_pin?(socket) do
    socket.assigns.server.owner_id == socket.assigns.current_user.id or
      Servers.has_permission?(socket.assigns.membership, Permissions.delete_messages())
  end

  # The Dissonance team (a platform admin who doesn't own the server) acting on a message:
  # recorded in the admin log with the channel and the message's author.
  defp record_team(socket, action, msg) do
    if Servers.team_actor?(socket.assigns.membership) do
      DissonanceWeb.TeamLog.record(socket.assigns.current_user, action, socket.assigns.server, msg.author_id, %{
        channel: socket.assigns.channel.name
      })
    end

    :ok
  end

  # The message `msg_id` if it belongs to the joined channel; nil otherwise (another channel or
  # server, gone, or not an id). Every action on a message goes through here, so a socket joined
  # to one channel can never touch messages of another.
  defp channel_message(msg_id, socket) do
    with {:ok, id} <- Ecto.UUID.cast(msg_id),
         %{channel_id: channel_id} = msg <- Messaging.get_message(id),
         true <- channel_id == socket.assigns.channel_id do
      msg
    else
      _ -> nil
    end
  end

end
