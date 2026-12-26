defmodule Dissonance.Analytics do
  @moduledoc """
  Read-only business intelligence for administrators.

  Everything here is aggregated from existing tables. Message *content* is never
  read: only counts, authors and timestamps. "Active" means "sent at least one
  message (channel or direct)" in the window, because sessions only record when
  they were created.

  Days and hours are computed in America/Sao_Paulo (the group's local time), not
  UTC, so the daily chart matches what people actually see. The zone is written
  literally in the SQL fragments: a bound parameter would differ between SELECT
  and GROUP BY and Postgres would reject the query.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.DirectMessaging.DirectMessage
  alias Dissonance.Messaging.{Attachment, Message}
  alias Dissonance.Profiles.UserGame
  alias Dissonance.Servers.{Server, ServerMember}

  @default_days 30
  @max_days 90
  @top 8

  @doc "Full report. `online` is the list of currently connected users (see `DissonanceWeb.Presence`)."
  def report(online, opts \\ []) do
    days = clamp_days(Keyword.get(opts, :days, @default_days))
    now = DateTime.utc_now()
    since = DateTime.add(now, -days * 86_400, :second)

    %{
      generatedAt: now,
      days: days,
      overview: overview(online, now),
      online: online_summary(online),
      messagesPerDay: per_day(Message, since, days),
      directMessagesPerDay: per_day(DirectMessage, since, days),
      signupsPerDay: per_day(User, since, days),
      activityByHour: activity_by_hour(since),
      topServers: top_servers(since),
      topChannels: top_channels(since),
      topUsers: top_users(since),
      topGames: top_games(),
      storage: storage()
    }
  end

  defp clamp_days(d) when is_integer(d), do: d |> max(7) |> min(@max_days)
  defp clamp_days(_), do: @default_days

  # ---------------------------------------------------------------------------
  # Overview
  # ---------------------------------------------------------------------------

  defp overview(online, now) do
    d7 = DateTime.add(now, -7 * 86_400, :second)
    d30 = DateTime.add(now, -30 * 86_400, :second)

    %{
      totalUsers: Repo.aggregate(User, :count),
      admins: Repo.aggregate(from(u in User, where: u.role in ["owner", "admin"]), :count),
      onlineNow: length(online),
      newUsers7d: count_since(User, d7),
      newUsers30d: count_since(User, d30),
      activeUsers7d: active_users(d7),
      activeUsers30d: active_users(d30),
      servers: Repo.aggregate(Server, :count),
      textChannels: Repo.aggregate(from(c in Channel, where: c.type == "text"), :count),
      voiceChannels: Repo.aggregate(from(c in Channel, where: c.type == "voice"), :count),
      messagesTotal: visible_messages(Message),
      messages24h: visible_messages_since(Message, DateTime.add(now, -86_400, :second)),
      directMessagesTotal: visible_messages(DirectMessage),
      directMessages24h: visible_messages_since(DirectMessage, DateTime.add(now, -86_400, :second)),
      membersPerServerAvg: members_per_server()
    }
  end

  defp count_since(schema, since),
    do: Repo.aggregate(from(r in schema, where: r.inserted_at >= ^since), :count)

  # Same rule as the charts: not deleted and, for channels, not the automatic welcome.
  defp visible_messages(schema),
    do: Repo.aggregate(exclude_deleted(from(m in schema), schema), :count)

  defp visible_messages_since(schema, since),
    do: Repo.aggregate(exclude_deleted(from(m in schema, where: m.inserted_at >= ^since), schema), :count)

  # Distinct authors across channel and direct messages. Two queries (not a UNION)
  # to keep binary_id handling simple.
  defp active_users(since) do
    channel =
      Repo.all(
        from m in Message,
          where: m.inserted_at >= ^since and m.deleted == false and m.kind == "user",
          distinct: true,
          select: m.author_id
      )

    direct =
      Repo.all(
        from m in DirectMessage,
          where: m.inserted_at >= ^since and m.deleted == false,
          distinct: true,
          select: m.author_id
      )

    (channel ++ direct) |> MapSet.new() |> MapSet.size()
  end

  defp members_per_server do
    servers = Repo.aggregate(Server, :count)

    if servers == 0 do
      0.0
    else
      # Admins inside hidden don't count.
      Float.round(Repo.aggregate(from(sm in ServerMember, where: not sm.hidden), :count) / servers, 1)
    end
  end

  # ---------------------------------------------------------------------------
  # Online now
  # ---------------------------------------------------------------------------

  defp online_summary(online) do
    %{
      total: length(online),
      inVoice: Enum.count(online, & &1.in_voice),
      byStatus:
        online
        |> Enum.frequencies_by(& &1.status)
        |> Enum.map(fn {status, count} -> %{status: status, count: count} end)
        |> Enum.sort_by(&(-&1.count)),
      users:
        online
        |> Enum.sort_by(&{!&1.in_voice, String.downcase(&1.display_name || "")})
        |> Enum.map(&Map.take(&1, [:id, :display_name, :avatar_url, :status, :in_voice]))
        |> Enum.map(fn u ->
          %{
            id: u.id,
            displayName: u.display_name,
            avatarUrl: u.avatar_url,
            status: u.status,
            inVoice: u.in_voice
          }
        end)
    }
  end

  # ---------------------------------------------------------------------------
  # Time series
  # ---------------------------------------------------------------------------

  # One entry per local day in the window, zero-filled.
  defp per_day(schema, since, days) do
    counts =
      from(r in schema,
        where: r.inserted_at >= ^since,
        group_by: fragment("(? AT TIME ZONE 'UTC' AT TIME ZONE 'America/Sao_Paulo')::date", r.inserted_at),
        select:
          {fragment("(? AT TIME ZONE 'UTC' AT TIME ZONE 'America/Sao_Paulo')::date", r.inserted_at),
           count(r.id)}
      )
      |> exclude_deleted(schema)
      |> Repo.all()
      |> Map.new()

    %{rows: [[today]]} = Ecto.Adapters.SQL.query!(Repo, "SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date", [])

    for offset <- (days - 1)..0//-1 do
      date = Date.add(today, -offset)
      %{date: Date.to_iso8601(date), count: Map.get(counts, date, 0)}
    end
  end

  defp exclude_deleted(query, User), do: query
  defp exclude_deleted(query, Message), do: where(query, [r], r.deleted == false and r.kind == "user")
  defp exclude_deleted(query, _schema), do: where(query, [r], r.deleted == false)

  defp activity_by_hour(since) do
    channel = hours(Message, since)
    direct = hours(DirectMessage, since)

    for hour <- 0..23 do
      %{hour: hour, count: Map.get(channel, hour, 0) + Map.get(direct, hour, 0)}
    end
  end

  defp hours(schema, since) do
    from(r in schema,
      where: r.inserted_at >= ^since,
      group_by:
        fragment("EXTRACT(HOUR FROM (? AT TIME ZONE 'UTC' AT TIME ZONE 'America/Sao_Paulo'))::int", r.inserted_at),
      select:
        {fragment("EXTRACT(HOUR FROM (? AT TIME ZONE 'UTC' AT TIME ZONE 'America/Sao_Paulo'))::int", r.inserted_at),
         count(r.id)}
    )
    |> exclude_deleted(schema)
    |> Repo.all()
    |> Map.new()
  end

  # ---------------------------------------------------------------------------
  # Rankings
  # ---------------------------------------------------------------------------

  defp top_servers(since) do
    Repo.all(
      from m in Message,
        join: c in Channel,
        on: c.id == m.channel_id,
        join: s in Server,
        on: s.id == c.server_id,
        where: m.inserted_at >= ^since and m.deleted == false and m.kind == "user",
        group_by: [s.id, s.name],
        order_by: [desc: count(m.id)],
        limit: ^@top,
        select: %{id: s.id, name: s.name, messages: count(m.id)}
    )
    |> Enum.map(&Map.put(&1, :members, member_count(&1.id)))
  end

  defp member_count(server_id),
    do: Repo.aggregate(from(sm in ServerMember, where: sm.server_id == ^server_id and not sm.hidden), :count)

  defp top_channels(since) do
    Repo.all(
      from m in Message,
        join: c in Channel,
        on: c.id == m.channel_id,
        join: s in Server,
        on: s.id == c.server_id,
        where: m.inserted_at >= ^since and m.deleted == false and m.kind == "user",
        group_by: [c.id, c.name, s.name],
        order_by: [desc: count(m.id)],
        limit: ^@top,
        select: %{id: c.id, name: c.name, server: s.name, messages: count(m.id)}
    )
  end

  defp top_users(since) do
    Repo.all(
      from m in Message,
        join: u in User,
        on: u.id == m.author_id,
        where: m.inserted_at >= ^since and m.deleted == false and m.kind == "user",
        group_by: [u.id, u.display_name, u.avatar_url],
        order_by: [desc: count(m.id)],
        limit: ^@top,
        select: %{id: u.id, displayName: u.display_name, avatarUrl: u.avatar_url, messages: count(m.id)}
    )
  end

  # Only people who turned the game activity switch on have rows here.
  defp top_games do
    Repo.all(
      from g in UserGame,
        group_by: g.name,
        order_by: [desc: sum(g.total_seconds)],
        limit: ^@top,
        select: %{
          name: g.name,
          totalSeconds: type(sum(g.total_seconds), :integer),
          players: count(g.user_id)
        }
    )
  end

  # ---------------------------------------------------------------------------
  # Storage
  # ---------------------------------------------------------------------------

  defp storage do
    %{files: files, bytes: bytes} =
      Repo.one(
        from a in Attachment,
          select: %{files: count(a.id), bytes: type(coalesce(sum(a.size), 0), :integer)}
      )

    %{files: files, bytes: bytes}
  end
end
