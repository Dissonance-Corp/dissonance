defmodule Dissonance.ChatAccess do
  @moduledoc """
  Single place that answers "can this user see this chat?".

  A chat is either a server channel (`"channel"`) or a direct message
  conversation (`"dm"`). Used by polls, reminders, search and focus mode.
  """

  alias Dissonance.{Channels, DirectMessaging, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Servers.Permissions

  def can_access?(%User{} = user, "channel", channel_id) do
    with true <- valid_uuid?(channel_id),
         %{server: server} when not is_nil(server) <- Channels.get_channel_with_server(channel_id) do
      Servers.member?(server, user)
    else
      _ -> false
    end
  end

  def can_access?(%User{id: user_id}, "dm", conversation_id) do
    valid_uuid?(conversation_id) and DirectMessaging.member?(conversation_id, user_id)
  end

  def can_access?(_user, _scope, _id), do: false

  @doc """
  True when the user may post in the chat, as with a message: in a channel, the owner or a
  member who may send messages; in a direct message, `DirectMessaging.can_send?/2` (a
  direct one closes with the friendship). A timeout is checked by the caller.
  """
  def can_write?(%User{} = user, "channel", channel_id) do
    with true <- valid_uuid?(channel_id),
         %{server: server} when not is_nil(server) <-
           Channels.get_channel_with_server(channel_id),
         %{} = membership <- Servers.get_membership(server, user) do
      server.owner_id == user.id or
        Servers.has_permission?(membership, Permissions.send_messages())
    else
      _ -> false
    end
  end

  def can_write?(%User{id: user_id}, "dm", conversation_id) do
    valid_uuid?(conversation_id) and DirectMessaging.can_send?(conversation_id, user_id)
  end

  def can_write?(_user, _scope, _id), do: false

  @doc "True for a well-formed UUID string."
  def valid_uuid?(value) when is_binary(value), do: match?({:ok, _}, Ecto.UUID.cast(value))
  def valid_uuid?(_), do: false
end
