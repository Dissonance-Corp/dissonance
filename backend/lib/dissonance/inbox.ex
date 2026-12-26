defmodule Dissonance.Inbox do
  @moduledoc """
  The inbox: what happened to a person while they looked elsewhere, kept on the server so
  every device shows the same list and what came while the app was closed.

  Kinds of item (`Dissonance.Inbox.Item.kinds/0`), each with its own `data`:

    * `mention`: a channel message names them, or uses @everyone/@here (`everyone: true`).
      Named mentions are kept even in a silenced channel; @everyone/@here only for those the
      message would notify (`Dissonance.FocusMode.notify_recipients/3`) who did not turn it off.
    * `reply`: a channel message answers one of theirs.
    * `reminder`: a "remind me" on a message came due (`Dissonance.Reminders`).
    * `calendar`: an event came into their calendar, an invite, an answer to their event, a
      cancellation, or "tomorrow" / "starting soon" (`notice` says which).
    * `friend_request`, `friend_accepted`, `nudge`.
    * `billing`: about the hosting plan of a server (`Dissonance.Billing.Notices`; `notice`
      says which: a charge failed, the trial ends tomorrow, the server is free again).

  Mentions and replies go read when the person reads that channel, and every item goes when
  the message it is about is deleted. Items older than 90 days, and past the newest
  300 of a person, go with `prune/1` (`Dissonance.Inbox.Sweeper`).

  On `user:<id>`: `inbox_item` (a new item, `serialize/1`), `inbox_read` (`%{ids}` or
  `%{all: true}`) and `inbox_removed` (`%{ids}`), so every device follows.
  """

  import Ecto.Query, warn: false

  alias Dissonance.{ChatAccess, FocusMode, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Inbox.Item
  alias Dissonance.Messaging.{Message, ReadState}

  @preview_length 140
  @page 50
  @max_page 100
  @keep_days 90
  @keep_per_user 300
  @mention_kinds ["mention", "reply"]

  # ---------------------------------------------------------------------------
  # Adding
  # ---------------------------------------------------------------------------

  @doc """
  A new channel `message` (already serialized as `serialized`, `DissonanceWeb.MessageJSON`):
  an item for each person of `audience` (those who may hear of it, the author and those who
  blocked them already out) it mentions or replies to. @everyone/@here count only for
  `notified` (`audience` after focus mode).
  """
  def channel_message(audience, notified, server, channel, %Message{} = message, serialized) do
    content = message.content || ""

    if audience == [] or (message.reply_to_id == nil and not String.contains?(content, "@")) do
      :ok
    else
      run(fn -> add_channel_message(audience, notified, server, channel, message, serialized) end)
    end
  end

  defp add_channel_message(audience, notified, server, channel, message, serialized) do
    content = message.content || ""

    replied_author =
      message.reply_to_id &&
        Repo.one(from m in Message, where: m.id == ^message.reply_to_id, select: m.author_id)

    everyone = FocusMode.everyone_mentioned?(content)

    # Those told of it, but those to whom @everyone is a plain message.
    notified =
      if everyone,
        do:
          MapSet.difference(
            MapSet.new(notified),
            FocusMode.everyone_suppressed(notified, channel.id)
          ),
        else: MapSet.new()

    people =
      Repo.all(
        # Guests from other instances hear of it at home (`Dissonance.Federation.Notify`).
        from u in User,
          where: u.id in ^audience and is_nil(u.home_domain),
          select: %{id: u.id, display_name: u.display_name, username: u.username}
      )

    base = %{
      serverId: server.id,
      serverName: server.name,
      channelId: channel.id,
      channelName: channel.name,
      # A thread's message: the text channel it hangs off (nil elsewhere).
      parentChannelId: channel.parent_channel_id,
      messageId: message.id,
      authorId: serialized[:authorId],
      authorName: serialized[:authorName],
      authorAvatar: serialized[:authorAvatar],
      preview: preview(content)
    }

    # Already there (reading the channel as it came): written as read.
    seen =
      Repo.all(
        from r in ReadState,
          where: r.channel_id == ^channel.id and r.last_read_message_id == ^message.id,
          select: r.user_id
      )
      |> MapSet.new()

    rows =
      Enum.flat_map(people, fn person ->
        by_name = FocusMode.mentions_by_name?(content, person)
        by_all = everyone and MapSet.member?(notified, person.id)

        cond do
          by_name or by_all -> [{person.id, "mention", Map.put(base, :everyone, not by_name)}]
          replied_author == person.id -> [{person.id, "reply", Map.put(base, :everyone, false)}]
          true -> []
        end
      end)

    rows
    |> Enum.map(fn {user_id, _, _} = row ->
      if MapSet.member?(seen, user_id),
        do: {user_id, elem(row, 1), elem(row, 2), now()},
        else: row
    end)
    |> insert(message_id: message.id, channel_id: channel.id)
  end

  @doc """
  An item of `kind` with `data` for each of `user_ids`. Options: `:message_id` (it goes when
  that message is deleted). Broadcasts `inbox_item` to each.
  """
  def push(user_ids, kind, data, opts \\ [])
      when kind in [
             "reminder",
             "calendar",
             "friend_request",
             "friend_accepted",
             "nudge",
             "billing"
           ] do
    user_ids
    |> List.wrap()
    |> Enum.uniq()
    |> Enum.map(&{&1, kind, data})
    |> insert(opts)
  end

  @doc "`push/4` to people from a calendar `notice` about `event` (`Dissonance.Calendar.serialize/1`)."
  def calendar(user_ids, notice, event, by \\ nil) do
    push(user_ids, "calendar", %{
      notice: notice,
      eventId: event[:id],
      title: event[:title],
      startsAt: event[:startsAt],
      serverName: event[:serverName],
      by: by && by.display_name,
      byId: by && by.id
    })
  end

  @doc "The data of an item about `user` (a friend request, a nudge): who, by name and face."
  def person(%User{} = user),
    do: %{fromId: user.id, fromName: user.display_name, fromAvatar: user.avatar_url}

  def person(user_id) when is_binary(user_id) do
    case Repo.get(User, user_id) do
      nil -> %{fromId: user_id, fromName: nil, fromAvatar: nil}
      user -> person(user)
    end
  end

  defp insert([], _opts), do: :ok

  defp insert(rows, opts) do
    now = DateTime.utc_now()

    entries =
      Enum.map(rows, fn row ->
        {user_id, kind, data} = {elem(row, 0), elem(row, 1), elem(row, 2)}

        %{
          id: Ecto.UUID.generate(),
          user_id: user_id,
          kind: kind,
          message_id: opts[:message_id],
          channel_id: opts[:channel_id],
          data: data,
          read_at: if(tuple_size(row) > 3, do: elem(row, 3)),
          inserted_at: now
        }
      end)

    entries
    |> Enum.chunk_every(1000)
    |> Enum.each(&Repo.insert_all(Item, &1))

    Enum.each(entries, fn entry ->
      DissonanceWeb.Endpoint.broadcast(
        "user:#{entry.user_id}",
        "inbox_item",
        serialize(struct(Item, entry))
      )
    end)
  end

  # A big server's @everyone is many rows and broadcasts: after the message's reply.
  defp run(fun) do
    if Application.get_env(:dissonance, :inbox_async, true) do
      {:ok, _} = Task.Supervisor.start_child(Dissonance.TaskSupervisor, fun)
      :ok
    else
      # Tests: inline, so nothing runs after the test (and its DB sandbox) is gone.
      fun.()
      :ok
    end
  end

  # ---------------------------------------------------------------------------
  # Reading
  # ---------------------------------------------------------------------------

  @doc """
  A page of the person's items, newest first. Options: `"before"` (an item's id: those older
  than it), `"limit"` (#{@page} by default, at most #{@max_page}), `"kinds"` (a list or
  comma-separated: only those).
  """
  def list(%User{id: user_id}, params \\ %{}) do
    limit =
      case Integer.parse(to_string(params["limit"] || @page)) do
        {n, _} when n > 0 -> min(n, @max_page)
        _ -> @page
      end

    from(i in Item,
      where: i.user_id == ^user_id,
      order_by: [desc: i.inserted_at, desc: i.id],
      limit: ^limit
    )
    |> only_kinds(params["kinds"])
    |> before(user_id, params["before"])
    |> Repo.all()
  end

  defp only_kinds(query, nil), do: query
  defp only_kinds(query, ""), do: query

  defp only_kinds(query, kinds) when is_binary(kinds),
    do: only_kinds(query, String.split(kinds, ","))

  defp only_kinds(query, kinds) when is_list(kinds),
    do: where(query, [i], i.kind in ^Enum.map(kinds, &String.trim(to_string(&1))))

  defp only_kinds(query, _), do: query

  defp before(query, user_id, id) when is_binary(id) do
    with true <- ChatAccess.valid_uuid?(id),
         %Item{inserted_at: at} <- Repo.get_by(Item, id: id, user_id: user_id) do
      where(query, [i], i.inserted_at < ^at or (i.inserted_at == ^at and i.id < ^id))
    else
      _ -> query
    end
  end

  defp before(query, _user_id, _), do: query

  @doc "How many of the person's items are unread."
  def unread_count(%User{id: user_id}),
    do:
      Repo.aggregate(from(i in Item, where: i.user_id == ^user_id and is_nil(i.read_at)), :count)

  # ---------------------------------------------------------------------------
  # Marking read, removing
  # ---------------------------------------------------------------------------

  @doc "Marks some of the person's items read (`ids`), or all of them (`:all`)."
  def mark_read(%User{id: user_id}, :all) do
    {n, _} =
      Repo.update_all(from(i in Item, where: i.user_id == ^user_id and is_nil(i.read_at)),
        set: [read_at: now()]
      )

    if n > 0, do: DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "inbox_read", %{all: true})
    :ok
  end

  def mark_read(%User{id: user_id}, ids) when is_list(ids) do
    ids = Enum.filter(ids, &ChatAccess.valid_uuid?/1)
    read_where(user_id, dynamic([i], i.id in ^ids))
  end

  @doc """
  The person read `channel_id` (`Dissonance.Messaging.mark_read/3`): its mentions and replies
  are read too.
  """
  def channel_read(user_id, channel_id) do
    read_where(user_id, dynamic([i], i.channel_id == ^channel_id and i.kind in @mention_kinds))
  end

  @doc "The person answered the friend request `friendship_id` (on any device): its item is read."
  def friend_request_answered(user_id, friendship_id) do
    read_where(
      user_id,
      dynamic(
        [i],
        i.kind == "friend_request" and
          fragment("?->>'friendshipId'", i.data) == ^to_string(friendship_id)
      )
    )
  end

  defp read_where(user_id, condition) do
    {_, ids} =
      Repo.update_all(
        from(i in Item,
          where: i.user_id == ^user_id and is_nil(i.read_at),
          where: ^condition,
          select: i.id
        ),
        set: [read_at: now()]
      )

    if ids != [],
      do: DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "inbox_read", %{ids: ids})

    :ok
  end

  @doc "Removes one of the person's items. `:ok` or `{:error, :not_found}`."
  def remove(%User{id: user_id}, id) do
    with true <- ChatAccess.valid_uuid?(id),
         {1, _} <- Repo.delete_all(from i in Item, where: i.id == ^id and i.user_id == ^user_id) do
      DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "inbox_removed", %{ids: [id]})
      :ok
    else
      _ -> {:error, :not_found}
    end
  end

  @doc "The message `message_id` was deleted: the items about it go, from every inbox."
  def forget_message(message_id) do
    {_, rows} =
      Repo.delete_all(
        from i in Item, where: i.message_id == ^message_id, select: {i.user_id, i.id}
      )

    rows
    |> Enum.group_by(&elem(&1, 0), &elem(&1, 1))
    |> Enum.each(fn {user_id, ids} ->
      DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "inbox_removed", %{ids: ids})
    end)
  end

  @doc """
  Old items go: those past #{@keep_days} days, and each person's past their newest
  #{@keep_per_user}. Returns how many.
  """
  def prune(now \\ DateTime.utc_now()) do
    cutoff = DateTime.add(now, -@keep_days * 86_400, :second)
    {old, _} = Repo.delete_all(from i in Item, where: i.inserted_at < ^cutoff)

    ranked =
      from i in Item,
        select: %{id: i.id, rank: over(row_number(), :per_user)},
        windows: [
          per_user: [partition_by: i.user_id, order_by: [desc: i.inserted_at, desc: i.id]]
        ]

    {extra, _} =
      Repo.delete_all(
        from i in Item,
          join: r in subquery(ranked),
          on: r.id == i.id,
          where: r.rank > @keep_per_user
      )

    old + extra
  end

  # ---------------------------------------------------------------------------
  # Shape
  # ---------------------------------------------------------------------------

  @doc "An item as the apps get it (REST and `inbox_item`)."
  def serialize(%Item{} = item) do
    %{
      id: item.id,
      kind: item.kind,
      read: not is_nil(item.read_at),
      createdAt: item.inserted_at,
      data: item.data
    }
  end

  # The message's start, on one line. Empty for one with only attachments (the apps say so).
  defp preview(content) do
    content |> String.replace(~r/\s+/, " ") |> String.trim() |> String.slice(0, @preview_length)
  end

  defp now, do: DateTime.utc_now() |> DateTime.truncate(:second)
end
