defmodule DissonanceWeb.MessagesController do
  @moduledoc """
  REST API for channel message history and HTTP fallback send.

  Endpoints:
    GET    /api/channels/:channel_id/messages           — paginated history
    POST   /api/channels/:channel_id/messages           — HTTP fallback send
  """

  use DissonanceWeb, :controller

  alias Dissonance.{Channels, Servers, Messaging}

  # ---------------------------------------------------------------------------
  # Helpers
  # ---------------------------------------------------------------------------

  defp load_channel_and_membership(conn, channel_id) do
    user = conn.assigns.current_user

    case Channels.get_channel_with_server(channel_id) do
      nil ->
        {:error, :not_found}

      channel ->
        membership = Servers.get_membership(channel.server, user)

        if is_nil(membership) do
          {:error, :forbidden}
        else
          {:ok, channel, membership}
        end
    end
  end

  @doc false
  defdelegate serialize_message(msg), to: DissonanceWeb.MessageJSON, as: :message

  # ---------------------------------------------------------------------------
  # GET /api/channels/:channel_id/messages
  # ---------------------------------------------------------------------------

  def index(conn, %{"channel_id" => channel_id} = params) do
    case load_channel_and_membership(conn, channel_id) do
      {:error, :not_found} ->
        conn |> put_status(404) |> json(%{error: "channel not found"})

      {:error, :forbidden} ->
        conn |> put_status(403) |> json(%{error: "not a member"})

      {:ok, channel, _membership} ->
        before_id = params["before"]
        limit = min(String.to_integer(params["limit"] || "50"), 100)
        # Where the server's plan shows only its newest messages (docs/hosting-plans.md).
        cutoff = Dissonance.Plans.messages_cutoff(channel.server)

        messages = Messaging.list_messages(channel_id, before_id: before_id, limit: limit, cutoff: cutoff)
        has_more = length(messages) == limit

        json(conn, %{
          messages: Enum.map(messages, &serialize_message/1),
          has_more: has_more,
          # The history ends here because of the plan, not because the channel is that young.
          older_hidden: not has_more and cutoff != nil
        })
    end
  end

  # ---------------------------------------------------------------------------
  # POST /api/channels/:channel_id/messages  (HTTP fallback)
  # ---------------------------------------------------------------------------

  def create(conn, %{"channel_id" => channel_id} = params) do
    case load_channel_and_membership(conn, channel_id) do
      {:error, :not_found} ->
        conn |> put_status(404) |> json(%{error: "channel not found"})

      {:error, :forbidden} ->
        conn |> put_status(403) |> json(%{error: "not a member"})

      {:ok, %{type: "polls"}, _membership} ->
        conn |> put_status(422) |> json(%{error: "channel does not accept messages"})

      {:ok, channel, membership} ->
        user = conn.assigns.current_user

        cond do
          not (Servers.has_permission?(membership, Dissonance.Servers.Permissions.send_messages()) or
                 channel.server.owner_id == user.id) ->
            conn |> put_status(403) |> json(%{error: "insufficient permissions"})

          # A moderator timed them out.
          (until = Servers.timed_out_until(channel.server.id, user.id)) != nil ->
            conn |> put_status(403) |> json(%{error: "timed_out", until: until})

          # A clip of a live, in a server whose plan has none.
          (refusal = Dissonance.Plans.check_clips(channel.server, params["attachments"])) != :ok ->
            {:error, {:plan_limit, key, max}} = refusal
            DissonanceWeb.PlanLimit.refuse(conn, key, max)

          # Per-user message limit and the channel's slow mode.
          (gate = Dissonance.RateLimit.check_channel_message(user.id, channel_id, membership, channel.server)) != :ok ->
            {:error, reason, seconds} = gate
            DissonanceWeb.Throttle.refuse(conn, seconds, reason)

          true ->
            attrs = %{
              content: params["content"],
              channel_id: channel_id,
              author_id: user.id,
              reply_to_id: params["reply_to_id"],
              attachments: params["attachments"] || []
            }

            case Messaging.create_message(attrs) do
              {:ok, message} ->
                serialized = serialize_message(message)
                # Broadcast via Phoenix PubSub so WebSocket subscribers receive it
                DissonanceWeb.Endpoint.broadcast("channel:#{channel_id}", "new_message", serialized)

                # Notify other members of this server
                server = channel.server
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

                conn |> put_status(201) |> json(%{message: serialized})

              {:error, changeset} ->
                errors =
                  Ecto.Changeset.traverse_errors(changeset, fn {msg, _} -> msg end)

                conn |> put_status(422) |> json(%{errors: errors})
            end
        end
    end
  end
end
