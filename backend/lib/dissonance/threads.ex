defmodule Dissonance.Threads do
  @moduledoc """
  Threads: a side conversation started from a message in a text channel.

  A thread is a `Channel` of type `"thread"` in the same server, tied to its parent channel
  and to the message it started from (one thread per message). Being a channel, its
  messages, reactions, pins, search, read state, slow mode and websocket topic work as in
  any channel; it never shows in the channel list.

  * **Who may:** anyone who can send messages in the server starts a thread and posts in
    it; the starter and anyone who can delete messages (or the owner) rename, archive and
    delete it.
  * **Archive:** by hand (`archived_at`), or after #{7} days without messages -- worked out
    when reading, with no background job. A new message brings it back.
  * **Who hears about it:** its followers (the starter, whoever posted, anyone who chose
    "Follow") and whoever is mentioned in a message; not the whole server.
  * **Where:** only text channels; no thread inside a thread.

  Changes are told to the parent channel's topic as `thread_updated` / `thread_deleted`
  (the message's summary and the channel's thread list), and to the thread's own topic
  (an open thread panel).
  """
  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.Messaging.Message
  alias Dissonance.Servers
  alias Dissonance.Servers.Permissions
  alias Dissonance.Threads.ThreadMember

  @idle_days 7
  @name_max 100

  # -- reading ---------------------------------------------------------------------------

  @doc "The thread with this id (a channel of type thread), with its server, or nil."
  def get(id) do
    with {:ok, _} <- Ecto.UUID.cast(id),
         %Channel{type: "thread"} = t <- Repo.get(Channel, id) do
      Repo.preload(t, :server)
    else
      _ -> nil
    end
  end

  @doc """
  The summary every client shows: `%{id, name, parentChannelId, parentMessageId, starterId,
  messageCount, lastMessageAt, archived}`.
  """
  def summary(%Channel{} = thread), do: hd(summaries([thread]))

  def summaries([]), do: []

  def summaries(threads) do
    ids = Enum.map(threads, & &1.id)

    stats =
      from(m in Message,
        where: m.channel_id in ^ids and m.deleted == false,
        group_by: m.channel_id,
        select: {m.channel_id, %{count: count(m.id), last: max(m.inserted_at)}}
      )
      |> Repo.all()
      |> Map.new()

    Enum.map(threads, fn t ->
      s = Map.get(stats, t.id, %{count: 0, last: nil})
      last = s.last || t.inserted_at

      %{
        id: t.id,
        name: t.name,
        parentChannelId: t.parent_channel_id,
        parentMessageId: t.parent_message_id,
        starterId: t.starter_id,
        messageCount: s.count,
        lastMessageAt: s.last,
        archived: archived?(t, last)
      }
    end)
  end

  @doc "Archived: by hand, or #{@idle_days} days since the last message (or the start)."
  def archived?(%Channel{archived_at: at}, _last) when not is_nil(at), do: true

  def archived?(%Channel{}, last) do
    NaiveDateTime.diff(NaiveDateTime.utc_now(), to_naive(last), :second) > @idle_days * 86_400
  end

  defp to_naive(%DateTime{} = d), do: DateTime.to_naive(d)
  defp to_naive(%NaiveDateTime{} = d), do: d

  @doc "The threads of a text channel: active ones first, each group by last activity."
  def list(parent_channel_id) do
    from(c in Channel, where: c.type == "thread" and c.parent_channel_id == ^parent_channel_id)
    |> Repo.all()
    |> summaries()
    |> Enum.sort_by(fn s -> {s.archived, -sort_time(s.lastMessageAt)} end)
  end

  defp sort_time(nil), do: 0

  defp sort_time(%NaiveDateTime{} = d),
    do: d |> DateTime.from_naive!("Etc/UTC") |> DateTime.to_unix()

  defp sort_time(%DateTime{} = d), do: DateTime.to_unix(d)

  @doc "Puts each message's thread summary in its `thread` field (nil when it has none)."
  def attach_summaries([]), do: []

  def attach_summaries(messages) do
    ids = Enum.map(messages, & &1.id)

    by_message =
      from(c in Channel, where: c.type == "thread" and c.parent_message_id in ^ids)
      |> Repo.all()
      |> summaries()
      |> Map.new(&{&1.parentMessageId, &1})

    Enum.map(messages, &%{&1 | thread: Map.get(by_message, &1.id)})
  end

  @doc "Whether `user_id` follows the thread."
  def following?(thread_id, user_id) do
    Repo.exists?(
      from(m in ThreadMember,
        where: m.thread_id == ^thread_id and m.user_id == ^user_id and m.followed
      )
    )
  end

  # -- writing ---------------------------------------------------------------------------

  @doc """
  `user` starts a thread from `message_id` (`name` blank: the start of the message).
  `{:ok, thread}` or `{:error, :not_found | :forbidden | :not_text | :exists | changeset}`.
  """
  def create(%User{} = user, message_id, name) do
    with {:ok, _} <- Ecto.UUID.cast(message_id) |> ok_or(:not_found),
         %Message{deleted: false} = msg <- Repo.get(Message, message_id) || {:error, :not_found},
         %Channel{} = parent <- Repo.get(Channel, msg.channel_id) |> Repo.preload(:server),
         :ok <- if(parent.type == "text", do: :ok, else: {:error, :not_text}),
         :ok <- can_post(user, parent.server),
         :ok <- not_timed_out(user, parent.server_id),
         :ok <- if(exists_for?(msg.id), do: {:error, :exists}, else: :ok) do
      name = clean_name(name, msg.content)

      Repo.transaction(fn ->
        thread =
          %Channel{
            type: "thread",
            server_id: parent.server_id,
            parent_channel_id: parent.id,
            parent_message_id: msg.id,
            starter_id: user.id,
            name: name,
            position: 0
          }
          |> Ecto.Changeset.change()
          |> Ecto.Changeset.validate_length(:name, min: 1, max: @name_max)
          |> Ecto.Changeset.unique_constraint(:parent_message_id,
            name: :channels_parent_message_id_index
          )
          |> Repo.insert()
          |> case do
            {:ok, t} -> t
            {:error, %Ecto.Changeset{errors: [parent_message_id: _]}} -> Repo.rollback(:exists)
            {:error, cs} -> Repo.rollback(cs)
          end

        follow!(thread.id, user.id, true)
        thread
      end)
      |> tap(fn
        {:ok, t} -> broadcast_updated(t)
        _ -> :ok
      end)
    else
      {:error, _} = err -> err
      _ -> {:error, :not_found}
    end
  end

  @doc "Renames and/or archives (`attrs`: `name`, `archived`). Starter or moderators only."
  def update(%User{} = user, %Channel{type: "thread"} = thread, attrs) do
    with :ok <- can_manage(user, thread),
         :ok <- not_timed_out(user, thread.server_id) do
      changes =
        []
        |> then(fn c ->
          if is_binary(attrs["name"]), do: [{:name, clean_name(attrs["name"], nil)} | c], else: c
        end)
        |> then(fn c ->
          case attrs["archived"] do
            true -> [{:archived_at, DateTime.utc_now() |> DateTime.truncate(:second)} | c]
            false -> [{:archived_at, nil} | c]
            _ -> c
          end
        end)

      thread
      |> Ecto.Changeset.change(changes)
      |> Ecto.Changeset.validate_length(:name, min: 1, max: @name_max)
      |> Repo.update()
      |> tap(fn
        {:ok, t} -> broadcast_updated(t)
        _ -> :ok
      end)
    end
  end

  @doc "Deletes the thread and its messages. Starter or moderators only."
  def delete(%User{} = user, %Channel{type: "thread"} = thread) do
    with :ok <- can_manage(user, thread),
         {:ok, _} <- Repo.delete(thread) do
      payload = %{id: thread.id, parentMessageId: thread.parent_message_id}

      DissonanceWeb.Endpoint.broadcast(
        "channel:#{thread.parent_channel_id}",
        "thread_deleted",
        payload
      )

      DissonanceWeb.Endpoint.broadcast("channel:#{thread.id}", "thread_deleted", payload)
      :ok
    end
  end

  @doc "Follows (`true`) or stops following the thread. Must be able to see it."
  def set_following(%User{} = user, %Channel{type: "thread"} = thread, followed) do
    if Servers.member?(thread.server, user) do
      follow!(thread.id, user.id, followed)
      :ok
    else
      {:error, :forbidden}
    end
  end

  @doc """
  `user_id` is no longer in `server_id` (kicked, banned or left): they stop following its
  threads. `audience/3` already leaves out whoever is not a member; this keeps someone who
  comes back from following again what they followed before.
  """
  def forget_member(server_id, user_id) do
    threads =
      from(c in Channel, where: c.server_id == ^server_id and c.type == "thread", select: c.id)

    Repo.delete_all(
      from(m in ThreadMember, where: m.user_id == ^user_id and m.thread_id in subquery(threads))
    )

    :ok
  end

  @doc """
  After a message was saved in `channel_id`: when it is a thread, the author follows it,
  it is no longer archived, and the parent channel hears the new count.
  """
  def after_message(%Message{channel_id: channel_id, author_id: author_id}) do
    case Repo.get(Channel, channel_id) do
      %Channel{type: "thread"} = thread ->
        follow!(thread.id, author_id, true, keep_unfollowed: true)

        thread =
          if thread.archived_at,
            do: thread |> Ecto.Changeset.change(archived_at: nil) |> Repo.update!(),
            else: thread

        broadcast_updated(thread)

      _ ->
        :ok
    end
  end

  @doc """
  Who hears about a new message in `thread` from `author_id`: its followers and whoever the
  message mentions (`@name`, `@everyone`/`@here` = the followers), never the author.

  Only people who are in the server now: following is kept per person and thread, apart from
  the membership, so it is checked against it here. Someone kicked, banned or gone must not
  go on getting the thread's messages on their own `user:<id>` topic.
  """
  def audience(%Channel{type: "thread"} = thread, author_id, content) do
    followers =
      from(m in ThreadMember,
        join: sm in Dissonance.Servers.ServerMember,
        on: sm.user_id == m.user_id and sm.server_id == ^thread.server_id,
        where: m.thread_id == ^thread.id and m.followed,
        select: m.user_id
      )
      |> Repo.all()

    mentioned =
      if is_binary(content) and String.contains?(content, "@") do
        from(sm in Dissonance.Servers.ServerMember,
          join: u in assoc(sm, :user),
          where: sm.server_id == ^thread.server_id,
          select: {u.id, u.display_name, u.username}
        )
        |> Repo.all()
        |> Enum.filter(fn {_, display, username} ->
          (is_binary(display) and String.contains?(content, "@" <> display)) or
            (is_binary(username) and String.contains?(content, "@" <> username))
        end)
        |> Enum.map(&elem(&1, 0))
      else
        []
      end

    (followers ++ mentioned) |> Enum.uniq() |> Enum.reject(&(&1 == author_id))
  end

  @doc """
  Who is told about a new message in `channel` (before the per-channel silences): in a
  thread, `audience/3`; anywhere else, every member of the server but the author.
  """
  def base_recipients(%Channel{type: "thread"} = thread, author_id, content),
    do: audience(thread, author_id, content)

  def base_recipients(%Channel{server_id: server_id}, author_id, _content) do
    from(sm in Dissonance.Servers.ServerMember,
      where: sm.server_id == ^server_id and sm.user_id != ^author_id,
      select: sm.user_id
    )
    |> Repo.all()
  end

  # -- internals ---------------------------------------------------------------------------

  defp exists_for?(message_id),
    do: Repo.exists?(from(c in Channel, where: c.parent_message_id == ^message_id))

  # A default from the message: its first line, cut at 40 characters.
  defp clean_name(name, content) do
    given = if is_binary(name), do: name |> String.trim() |> String.slice(0, @name_max), else: ""

    cond do
      given != "" ->
        given

      is_binary(content) and String.trim(content) != "" ->
        content |> String.split("\n") |> hd() |> String.trim() |> String.slice(0, 40)

      true ->
        "Tópico"
    end
  end

  # A member a moderator timed out reads, but neither starts a thread nor renames or archives one.
  defp not_timed_out(%User{id: user_id}, server_id) do
    case Servers.timed_out_until(server_id, user_id) do
      nil -> :ok
      until -> {:error, {:timed_out, until}}
    end
  end

  defp can_post(%User{} = user, server) do
    case Servers.get_membership(server, user) do
      nil ->
        {:error, :forbidden}

      membership ->
        if server.owner_id == user.id or
             Servers.has_permission?(membership, Permissions.send_messages()),
           do: :ok,
           else: {:error, :forbidden}
    end
  end

  defp can_manage(%User{id: user_id} = user, %Channel{} = thread) do
    server = thread.server || Repo.preload(thread, :server).server

    cond do
      thread.starter_id == user_id ->
        :ok

      server.owner_id == user_id ->
        :ok

      (m = Servers.get_membership(server, user)) &&
          Servers.has_permission?(m, Permissions.delete_messages()) ->
        :ok

      true ->
        {:error, :forbidden}
    end
  end

  # `keep_unfollowed`: posting doesn't undo an explicit "Unfollow".
  defp follow!(thread_id, user_id, followed, opts \\ []) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)
    conflict = if opts[:keep_unfollowed], do: :nothing, else: {:replace, [:followed, :updated_at]}

    Repo.insert!(
      %ThreadMember{
        thread_id: thread_id,
        user_id: user_id,
        followed: followed,
        inserted_at: now,
        updated_at: now
      },
      on_conflict: conflict,
      conflict_target: [:thread_id, :user_id]
    )
  end

  defp broadcast_updated(%Channel{} = thread) do
    s = summary(thread)
    DissonanceWeb.Endpoint.broadcast("channel:#{thread.parent_channel_id}", "thread_updated", s)
    DissonanceWeb.Endpoint.broadcast("channel:#{thread.id}", "thread_updated", s)
    :ok
  end

  defp ok_or({:ok, _} = ok, _), do: ok
  defp ok_or(_, reason), do: {:error, reason}
end
