defmodule Dissonance.FocusMode do
  @moduledoc """
  Focus mode: silence a server channel and get a short summary when it is
  opened again.

  A muted channel no longer sends `new_server_message` to the user (no unread
  badge, sound or desktop notification). A silence can last a while
  (`muted_until`) or until turned back on. Friend nudges are a separate event
  (`nudge_received`) and are intentionally not affected.

  Per channel the user can also pick a notification level: "mentions" (only
  messages that mention them or @everyone/@here) or "none".

  A whole server can be silenced the same way, and has a level its channels follow unless
  they have their own, plus: @everyone/@here as plain messages, no notice of events that
  invite the whole server, no pushes on the phone (`ServerNotificationSetting`). A change is
  sent to the user's other devices as `server_notifications` on `user:<id>`.

  The summary covers messages written by other people since the later of
  `muted_at` and the user's last read position.
  """

  import Ecto.Query, warn: false

  alias Dissonance.{ChatAccess, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.FocusMode.{ChannelMute, ChannelNotificationLevel, ServerNotificationSetting}
  alias Dissonance.Messaging.{Message, ReadState}
  alias Dissonance.Servers.ServerMember

  @max_scanned 500
  @max_authors 5
  @max_links 5
  @max_mentions 5
  @preview_length 120
  @url_regex ~r{https?://[^\s<>"'\)\]]+}i

  # ---------------------------------------------------------------------------
  # Mute / unmute
  # ---------------------------------------------------------------------------

  @doc """
  Silences a channel for the user, for `minutes` or (nil) until turned back on.
  Muting again changes how long it lasts but keeps when it started.
  Returns `{:ok, %{muted_at, muted_until}}`.
  """
  def mute(%User{} = user, channel_id, minutes \\ nil) do
    if ChatAccess.can_access?(user, "channel", channel_id) do
      now = DateTime.utc_now() |> DateTime.truncate(:second)
      until = if is_integer(minutes) and minutes > 0, do: DateTime.add(now, minutes * 60, :second), else: nil

      # An expired silence is a fresh one: it starts again now.
      Repo.delete_all(
        from m in ChannelMute,
          where:
            m.user_id == ^user.id and m.channel_id == ^channel_id and
              not is_nil(m.muted_until) and m.muted_until <= ^now
      )

      Repo.insert(
        %ChannelMute{user_id: user.id, channel_id: channel_id, muted_at: now, muted_until: until},
        on_conflict: {:replace, [:muted_until]},
        conflict_target: [:user_id, :channel_id]
      )

      {:ok, active_mute(user.id, channel_id)}
    else
      {:error, :not_found}
    end
  end

  @doc "Re-enables a channel. Idempotent."
  def unmute(%User{id: user_id}, channel_id) do
    if ChatAccess.valid_uuid?(channel_id) do
      Repo.delete_all(
        from m in ChannelMute, where: m.user_id == ^user_id and m.channel_id == ^channel_id
      )
    end

    :ok
  end

  @doc "Channels the user has silenced right now: `[%{channel_id, muted_at, muted_until}]`."
  def list_muted(%User{id: user_id}) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    Repo.all(
      from m in ChannelMute,
        where: m.user_id == ^user_id and (is_nil(m.muted_until) or m.muted_until > ^now),
        order_by: [asc: m.muted_at],
        select: %{channel_id: m.channel_id, muted_at: m.muted_at, muted_until: m.muted_until}
    )
  end

  @doc "Removes from `user_ids` everyone who silenced `channel_id` (silences still in effect)."
  def reject_muted([], _channel_id), do: []

  def reject_muted(user_ids, channel_id) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    muted =
      Repo.all(
        from m in ChannelMute,
          where:
            m.channel_id == ^channel_id and m.user_id in ^user_ids and
              (is_nil(m.muted_until) or m.muted_until > ^now),
          select: m.user_id
      )

    user_ids -- muted
  end

  @doc """
  Who should be told about a new message in `channel_id`: drops those who silenced
  it or its server, those who chose "none", and, unless the message mentions them (or uses
  @everyone/@here, which they did not turn off), those who chose "mentions". A channel
  without a level of its own follows the server's.

  A mention is `@` plus the display name, the username, or the first word of the
  display name ("@Raul" mentions "Raul Sousa"), as people type it on a phone without
  picking from the suggestions.
  """
  def notify_recipients([], _channel_id, _content), do: []

  def notify_recipients(user_ids, channel_id, content) do
    user_ids = reject_muted(user_ids, channel_id)
    now = DateTime.utc_now()
    settings = settings_for_channel(user_ids, channel_id)
    user_ids = Enum.reject(user_ids, &server_muted?(settings[&1], now))

    own =
      Repo.all(
        from l in ChannelNotificationLevel,
          where: l.channel_id == ^channel_id and l.user_id in ^user_ids,
          select: {l.user_id, l.level}
      )
      |> Map.new()

    levels = Map.new(user_ids, &{&1, own[&1] || (settings[&1] && settings[&1].level) || "all"})
    by_mention = for {user_id, "mentions"} <- levels, do: user_id

    content = content || ""
    everyone_mentioned = everyone_mentioned?(content)

    mentioned =
      if by_mention == [] do
        MapSet.new()
      else
        from(u in User,
          where: u.id in ^by_mention,
          select: {u.id, u.display_name, u.username}
        )
        |> Repo.all()
        |> Enum.filter(fn {id, display_name, username} ->
          (everyone_mentioned and not suppresses_everyone?(settings[id])) or
            mentions_user?(content, display_name, username)
        end)
        |> MapSet.new(&elem(&1, 0))
      end

    Enum.filter(user_ids, fn id ->
      levels[id] == "all" or (levels[id] == "mentions" and MapSet.member?(mentioned, id))
    end)
  end

  @doc """
  Those of `user_ids` to whom an @everyone or @here in `channel_id` is not a mention: they
  turned it off for the server.
  """
  def everyone_suppressed(user_ids, channel_id) do
    for {user_id, setting} <- settings_for_channel(user_ids, channel_id),
        suppresses_everyone?(setting),
        into: MapSet.new(),
        do: user_id
  end

  @doc "Drops those who want no pushes on the phone from `server_id`."
  def with_mobile_push([], _server_id), do: []

  def with_mobile_push(user_ids, server_id) do
    user_ids --
      Repo.all(
        from s in ServerNotificationSetting,
          where: s.server_id == ^server_id and s.user_id in ^user_ids and not s.mobile_push,
          select: s.user_id
      )
  end

  @doc "Drops those who want no notice of events that invite `server_id`, or silenced it."
  def reject_events_muted([], _server_id), do: []

  def reject_events_muted(user_ids, server_id) do
    now = DateTime.utc_now()

    quiet =
      from(s in ServerNotificationSetting,
        where: s.server_id == ^server_id and s.user_id in ^user_ids
      )
      |> Repo.all()
      |> Enum.filter(&(&1.mute_events or server_muted?(&1, now)))
      |> Enum.map(& &1.user_id)

    user_ids -- quiet
  end

  # The settings of `user_ids` for the server `channel_id` is in, by user.
  defp settings_for_channel([], _channel_id), do: %{}

  defp settings_for_channel(user_ids, channel_id) do
    from(s in ServerNotificationSetting,
      join: c in Channel,
      on: c.server_id == s.server_id,
      where: c.id == ^channel_id and s.user_id in ^user_ids
    )
    |> Repo.all()
    |> Map.new(&{&1.user_id, &1})
  end

  defp server_muted?(nil, _now), do: false
  defp server_muted?(%{muted_at: nil}, _now), do: false
  defp server_muted?(%{muted_until: nil}, _now), do: true
  defp server_muted?(%{muted_until: until}, now), do: DateTime.compare(until, now) == :gt

  defp suppresses_everyone?(setting), do: setting != nil and setting.suppress_everyone

  @doc "Whether `content` uses @everyone or @here."
  def everyone_mentioned?(content),
    do: Regex.match?(~r/(?<![\w])@(everyone|here)(?![\w])/iu, content || "")

  @doc "`mentioned?/2`, @everyone/@here not counting for those in `suppressed` (`everyone_suppressed/2`)."
  def mentioned?(content, person, suppressed) do
    if MapSet.member?(suppressed, person.id),
      do: mentions_by_name?(content, person),
      else: mentioned?(content, person)
  end

  @doc "Whether `content` mentions `user` by name, or everyone (@everyone, @here)."
  def mentioned?(content, %{display_name: display_name, username: username}) do
    content = content || ""
    everyone_mentioned?(content) or mentions_user?(content, display_name, username)
  end

  @doc "Whether `content` mentions `user` by name (not @everyone/@here)."
  def mentions_by_name?(content, %{display_name: display_name, username: username}),
    do: mentions_user?(content || "", display_name, username)

  defp mentions_user?(content, display_name, username) do
    case user_mention_regex(display_name, username) do
      nil -> false
      regex -> Regex.match?(regex, content)
    end
  end

  # ---------------------------------------------------------------------------
  # Notification levels
  # ---------------------------------------------------------------------------

  @doc """
  Sets what the user hears from a channel: "all", "mentions" or "none". "all" removes the
  choice, unless the server's own level is another. Returns `{:ok, level}` or
  `{:error, :not_found | :invalid}`.
  """
  def set_level(%User{} = user, channel_id, level) do
    cond do
      not ChatAccess.can_access?(user, "channel", channel_id) ->
        {:error, :not_found}

      level == "all" and server_level(user.id, channel_id) == "all" ->
        Repo.delete_all(
          from l in ChannelNotificationLevel,
            where: l.user_id == ^user.id and l.channel_id == ^channel_id
        )

        {:ok, "all"}

      level in ChannelNotificationLevel.levels() ->
        Repo.insert(
          %ChannelNotificationLevel{user_id: user.id, channel_id: channel_id, level: level},
          on_conflict: {:replace, [:level, :updated_at]},
          conflict_target: [:user_id, :channel_id]
        )

        {:ok, level}

      true ->
        {:error, :invalid}
    end
  end

  defp server_level(user_id, channel_id) do
    case settings_for_channel([user_id], channel_id) do
      %{^user_id => setting} -> setting.level
      _ -> "all"
    end
  end

  @doc "The user's notification choices: `[%{channel_id, level}]` (others follow their server)."
  def list_levels(%User{id: user_id}) do
    Repo.all(
      from l in ChannelNotificationLevel,
        where: l.user_id == ^user_id,
        select: %{channel_id: l.channel_id, level: l.level}
    )
  end

  defp active_mute(user_id, channel_id) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    Repo.one(
      from m in ChannelMute,
        where:
          m.user_id == ^user_id and m.channel_id == ^channel_id and
            (is_nil(m.muted_until) or m.muted_until > ^now),
        select: %{muted_at: m.muted_at, muted_until: m.muted_until}
    )
  end

  defp muted_at(user_id, channel_id) do
    case active_mute(user_id, channel_id) do
      %{muted_at: muted_at} -> muted_at
      nil -> nil
    end
  end

  # ---------------------------------------------------------------------------
  # Whole servers
  # ---------------------------------------------------------------------------

  @doc "The user's settings of the servers they are in (those never changed are absent)."
  def list_servers(%User{id: user_id}) do
    Repo.all(
      from s in ServerNotificationSetting,
        join: sm in ServerMember,
        on: sm.server_id == s.server_id and sm.user_id == s.user_id,
        where: s.user_id == ^user_id
    )
  end

  @doc """
  Changes the user's choices for a server: any of `"level"` ("all", "mentions", "none"),
  `"suppress_everyone"`, `"mute_events"` and `"mobile_push"`. Returns `{:ok, setting}` or
  `{:error, :not_found | :invalid}`.
  """
  def update_server(%User{} = user, server_id, attrs) do
    change_server(user, server_id, &ServerNotificationSetting.changeset(&1, attrs))
  end

  @doc """
  Silences a whole server, for `minutes` or (nil) until turned back on. Again changes how
  long it lasts but keeps when it started.
  """
  def mute_server(%User{} = user, server_id, minutes \\ nil) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    until =
      if is_integer(minutes) and minutes > 0, do: DateTime.add(now, minutes * 60, :second)

    change_server(user, server_id, fn setting ->
      since = if server_muted?(setting, now), do: setting.muted_at, else: now
      Ecto.Changeset.change(setting, muted_at: since, muted_until: until)
    end)
  end

  @doc "Turns a server back on. Idempotent."
  def unmute_server(%User{} = user, server_id) do
    change_server(user, server_id, &Ecto.Changeset.change(&1, muted_at: nil, muted_until: nil))
  end

  defp change_server(user, server_id, change) do
    if in_server?(user, server_id) do
      setting =
        Repo.get_by(ServerNotificationSetting, user_id: user.id, server_id: server_id) ||
          %ServerNotificationSetting{user_id: user.id, server_id: server_id}

      case setting |> change.() |> Repo.insert_or_update() do
        {:ok, saved} ->
          DissonanceWeb.Endpoint.broadcast(
            "user:#{user.id}",
            "server_notifications",
            serialize_server(saved)
          )

          {:ok, saved}

        {:error, _changeset} ->
          {:error, :invalid}
      end
    else
      {:error, :not_found}
    end
  end

  defp in_server?(%User{id: user_id}, server_id) do
    ChatAccess.valid_uuid?(server_id) and
      Repo.exists?(
        from sm in ServerMember, where: sm.server_id == ^server_id and sm.user_id == ^user_id
      )
  end

  @doc "A server's settings as the apps get them. A silence that ended is not silenced."
  def serialize_server(%ServerNotificationSetting{} = s) do
    muted = server_muted?(s, DateTime.utc_now())

    %{
      serverId: s.server_id,
      muted: muted,
      mutedUntil: if(muted, do: s.muted_until),
      level: s.level,
      suppressEveryone: s.suppress_everyone,
      muteEvents: s.mute_events,
      mobilePush: s.mobile_push
    }
  end

  # ---------------------------------------------------------------------------
  # Summary
  # ---------------------------------------------------------------------------

  @doc """
  Summary of what the user missed in a silenced channel.

  Returns `{:ok, summary}` or `{:error, :not_found}` when the user cannot see
  the channel or has not silenced it.
  """
  def summary(%User{} = user, channel_id) do
    with true <- ChatAccess.can_access?(user, "channel", channel_id),
         since when not is_nil(since) <- summary_start(user.id, channel_id) do
      {:ok, build_summary(user, channel_id, since)}
    else
      _ -> {:error, :not_found}
    end
  end

  defp summary_start(user_id, channel_id) do
    muted_at = muted_at(user_id, channel_id)

    last_read_at =
      Repo.one(
        from r in ReadState,
          where: r.user_id == ^user_id and r.channel_id == ^channel_id,
          select: r.last_read_at
      )

    case {muted_at, last_read_at} do
      {nil, _} -> nil
      {muted, nil} -> muted
      {muted, read} -> if DateTime.compare(read, muted) == :gt, do: read, else: muted
    end
  end

  defp build_summary(user, channel_id, since) do
    user_id = user.id

    rows =
      Repo.all(
        from m in Message,
          join: a in assoc(m, :author),
          where:
            m.channel_id == ^channel_id and m.deleted == false and m.kind == "user" and
              m.author_id != ^user_id and m.inserted_at > ^since,
          order_by: [asc: m.inserted_at, asc: m.id],
          limit: ^(@max_scanned + 1),
          select: %{
            id: m.id,
            content: m.content,
            author_id: m.author_id,
            author_name: a.display_name,
            inserted_at: m.inserted_at
          }
      )

    truncated = length(rows) > @max_scanned
    messages = Enum.take(rows, @max_scanned)
    mention_regex = user_mention_regex(user.display_name, user.username)

    %{
      since: since,
      total: length(messages),
      truncated: truncated,
      authors: top_authors(messages),
      links: links(messages),
      mentions: mentions(messages, mention_regex)
    }
  end

  defp top_authors(messages) do
    messages
    |> Enum.group_by(& &1.author_id)
    |> Enum.map(fn {author_id, list} ->
      %{authorId: author_id, authorName: hd(list).author_name, count: length(list)}
    end)
    |> Enum.sort_by(&{-&1.count, &1.authorName || ""})
    |> Enum.take(@max_authors)
  end

  defp links(messages) do
    messages
    |> Enum.flat_map(fn m ->
      @url_regex
      |> Regex.scan(m.content || "")
      |> Enum.map(fn [url] -> %{url: clean_url(url), authorName: m.author_name, messageId: m.id} end)
    end)
    |> Enum.uniq_by(& &1.url)
    |> Enum.take(@max_links)
  end

  defp clean_url(url), do: url |> String.trim_trailing(".") |> String.trim_trailing(",") |> String.slice(0, 300)

  defp mentions(messages, mention_regex) do
    messages
    |> Enum.flat_map(fn m ->
      content = m.content || ""

      cond do
        mention_regex && Regex.match?(mention_regex, content) -> [mention(m, "user")]
        Regex.match?(~r/(?<![\w])@(everyone|here)(?![\w])/iu, content) -> [mention(m, "everyone")]
        true -> []
      end
    end)
    |> Enum.take(-@max_mentions)
  end

  defp mention(m, kind) do
    %{
      messageId: m.id,
      authorName: m.author_name,
      kind: kind,
      preview: String.slice(m.content || "", 0, @preview_length)
    }
  end

  # `@` + display name, username or first word of the display name. Longest first, so
  # "@Raul Sousa" is taken whole; the lookahead keeps "@Raul" from matching "@Raulzito".
  defp user_mention_regex(display_name, username) do
    first_word = display_name |> to_string() |> String.split(~r/\s+/u, trim: true) |> List.first()

    names =
      [display_name, username, first_word]
      |> Enum.filter(&(is_binary(&1) and &1 != ""))
      |> Enum.uniq()
      |> Enum.sort_by(&(-String.length(&1)))

    case names do
      [] ->
        nil

      names ->
        alternatives = Enum.map_join(names, "|", &Regex.escape/1)
        Regex.compile!("(?<![\\w])@(?:" <> alternatives <> ")(?![\\w])", "iu")
    end
  end
end
