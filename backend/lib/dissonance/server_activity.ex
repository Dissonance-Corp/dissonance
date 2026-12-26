defmodule Dissonance.ServerActivity do
  @moduledoc """
  What the server list needs to know about each server the user belongs to:

    * which of its channels are voice channels (the client combines this with
      presence to show the "someone is in a call" speaker icon);
    * how many unread text messages each text channel has.

  A message is unread when it was written by someone else, is not deleted, is a
  regular user message (not the automatic welcome), and is newer than the last
  message the user read in that channel. When the user never read the channel,
  only messages since they joined the server count, so old history of a server
  they just joined does not show up as unread. Channels silenced in focus mode
  (while the silence lasts) or set to "mentions"/"none" never count, nor those of a server
  silenced or set so (unless the channel itself is set to "all").
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.FocusMode.{ChannelMute, ChannelNotificationLevel, ServerNotificationSetting}
  alias Dissonance.Messaging.{Message, ReadState}
  alias Dissonance.Servers.ServerMember

  @doc "Returns `%{voice_channels: [...], unread: [...]}` for the user."
  def for_user(%User{id: user_id}) do
    %{voice_channels: voice_channels(user_id), unread: unread(user_id)}
  end

  defp voice_channels(user_id) do
    Repo.all(
      from c in Channel,
        join: sm in ServerMember,
        on: sm.server_id == c.server_id and sm.user_id == ^user_id,
        where: c.type == "voice",
        select: %{channel_id: c.id, server_id: c.server_id}
    )
  end

  defp unread(user_id) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    Repo.all(
      from m in Message,
        join: c in Channel,
        on: c.id == m.channel_id and c.type == "text",
        join: sm in ServerMember,
        on: sm.server_id == c.server_id and sm.user_id == ^user_id,
        left_join: rs in ReadState,
        on: rs.channel_id == c.id and rs.user_id == ^user_id,
        left_join: lm in Message,
        on: lm.id == rs.last_read_message_id,
        # Only silences still in effect (a timed one that ended counts again).
        left_join: mute in ChannelMute,
        on:
          mute.channel_id == c.id and mute.user_id == ^user_id and
            (is_nil(mute.muted_until) or mute.muted_until > ^now),
        # Channels on "mentions" or "none" show no unread count either.
        left_join: own in ChannelNotificationLevel,
        on: own.channel_id == c.id and own.user_id == ^user_id,
        # And what the whole server is set to.
        left_join: ss in ServerNotificationSetting,
        on: ss.server_id == c.server_id and ss.user_id == ^user_id,
        where:
          is_nil(ss.muted_at) or (not is_nil(ss.muted_until) and ss.muted_until <= ^now),
        where: fragment("coalesce(?, ?, 'all') = 'all'", own.level, ss.level),
        where:
          is_nil(mute.id) and m.deleted == false and m.kind == "user" and
            m.author_id != ^user_id and
            ((not is_nil(lm.id) and m.inserted_at > lm.inserted_at) or
               (is_nil(lm.id) and m.inserted_at > sm.joined_at)),
        group_by: [c.id, c.server_id],
        select: %{channel_id: c.id, server_id: c.server_id, count: count(m.id)}
    )
  end
end
