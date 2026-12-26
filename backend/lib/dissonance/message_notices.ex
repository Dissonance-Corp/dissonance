defmodule Dissonance.MessageNotices do
  @moduledoc """
  What a new channel message is to each person told about it (`new_server_message` on
  `user:<id>`): whether it mentions them (by name, or @everyone/@here, as
  `Dissonance.FocusMode.mentioned?/3` reads it) and whether it replies to a message of theirs.
  The apps play a different sound for each (a mention, a reply, a plain message).
  """

  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.FocusMode
  alias Dissonance.Messaging.Message

  @doc "`%{user_id => %{mentioned: boolean, repliedTo: boolean}}` for `user_ids`."
  def flags([], _message), do: %{}

  def flags(user_ids, %{content: content, reply_to_id: reply_to_id} = message) do
    suppressed =
      if is_binary(content) and FocusMode.everyone_mentioned?(content),
        do: FocusMode.everyone_suppressed(user_ids, message.channel_id),
        else: MapSet.new()

    replied_author =
      reply_to_id && Repo.one(from m in Message, where: m.id == ^reply_to_id, select: m.author_id)

    people =
      Repo.all(
        from u in User,
          where: u.id in ^user_ids,
          select: %{id: u.id, display_name: u.display_name, username: u.username}
      )

    Map.new(people, fn person ->
      {person.id,
       %{
         mentioned: is_binary(content) and FocusMode.mentioned?(content, person, suppressed),
         repliedTo: replied_author == person.id
       }}
    end)
  end

  @doc "The flags of one person (`flags/2`'s result), both false when missing."
  def for_user(flags, user_id), do: Map.get(flags, user_id, %{mentioned: false, repliedTo: false})
end
