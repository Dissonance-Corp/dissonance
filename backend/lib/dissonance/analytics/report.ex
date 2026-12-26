defmodule Dissonance.Analytics.Report do
  @moduledoc """
  The admin BI, read from the daily aggregates (`Dissonance.Analytics.Rollup`): the cost depends
  on the number of days and servers asked for, not on how many messages exist.

  A report covers `from..to` (local days, inclusive), for the whole platform or one server, and
  compares each number with the period of the same length right before it.

  "Active" = wrote at least one message (in a channel, or a direct message for the whole
  platform) on that day. Sign-ups and direct messages belong to no server: with a server filter,
  "new members" are the people who joined that server.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Analytics.Rollup
  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.Messaging.Attachment
  alias Dissonance.Servers.{Server, ServerMember}

  @top 10
  @max_days 366

  @doc "The longest period one report may cover, in days."
  def max_days, do: @max_days

  @doc """
  Builds the report. `online` is the list of connected users (see `DissonanceWeb.Presence`).

  Options: `:from` and `:to` (`Date`, default the last 30 days), `:server_id` (default the whole
  platform). `{:error, :not_found}` for an unknown server.
  """
  def build(online, opts \\ []) do
    {from, to} = period(opts)
    days = Date.diff(to, from) + 1
    prev_to = Date.add(from, -1)
    prev_from = Date.add(prev_to, -(days - 1))

    with {:ok, server} <- server(Keyword.get(opts, :server_id)) do
      scope = scope(server)

      {:ok,
       %{
         generatedAt: DateTime.utc_now(),
         period: %{from: from, to: to, days: days},
         previousPeriod: %{from: prev_from, to: prev_to},
         server: server && %{id: server.id, name: server.name, iconUrl: server.icon_url},
         rolledUpFrom: Rollup.state("backfilled_from"),
         kpis: kpis(scope, {from, to}, {prev_from, prev_to}),
         daily: daily(scope, from, to),
         # The same series for the period before, to draw beside it (day 1 with day 1).
         previousDaily: daily(scope, prev_from, prev_to),
         heatmap: heatmap(scope, from, to),
         voiceHeatmap: voice_heatmap(scope, from, to),
         topChannels: top_channels(scope, from, to),
         topVoiceChannels: top_voice_channels(scope, from, to),
         topVoiceUsers: top_voice_users(scope, from, to),
         topUsers: top_users(scope, from, to),
         topServers: if(server, do: [], else: top_servers(from, to)),
         topGames: top_games(scope),
         totals: totals(scope),
         online: online_summary(online, scope)
       }}
    end
  end

  @doc "Servers whose name contains `query` (for the filter), at most 20, most active first."
  def search_servers(query) when is_binary(query) do
    term = "%" <> String.replace(String.trim(query), ~w(\\ % _), &("\\" <> &1)) <> "%"
    since = Date.add(Rollup.today(), -30)

    activity =
      from(cd in "analytics_channel_days",
        where: cd.day >= ^since,
        group_by: cd.server_id,
        select: %{server_id: cd.server_id, messages: sum(cd.messages)}
      )

    Repo.all(
      from s in Server,
        left_join: a in subquery(activity),
        on: a.server_id == s.id,
        where: ilike(s.name, ^term),
        order_by: [desc_nulls_last: a.messages, asc: s.name],
        limit: 20,
        select: %{id: s.id, name: s.name, iconUrl: s.icon_url}
    )
  end

  # ---------------------------------------------------------------------------
  # Period and scope
  # ---------------------------------------------------------------------------

  defp period(opts) do
    to = Keyword.get(opts, :to) || Rollup.today()
    from = Keyword.get(opts, :from) || Date.add(to, -29)
    {from, to} = if Date.compare(from, to) == :gt, do: {to, from}, else: {from, to}
    # Never more than a year: the oldest days are dropped.
    if Date.diff(to, from) >= @max_days, do: {Date.add(to, -(@max_days - 1)), to}, else: {from, to}
  end

  defp server(nil), do: {:ok, nil}

  defp server(id) do
    with {:ok, uuid} <- Ecto.UUID.cast(id),
         %Server{} = server <- Repo.get(Server, uuid) do
      {:ok, server}
    else
      _ -> {:error, :not_found}
    end
  end

  # `:all`, or the server's id as stored (16 bytes) for the raw queries.
  defp scope(nil), do: :all
  defp scope(%Server{id: id}), do: {:server, Ecto.UUID.dump!(id)}

  # ---------------------------------------------------------------------------
  # KPIs
  # ---------------------------------------------------------------------------

  defp kpis(scope, current, previous) do
    [cur, prev] =
      for {from, to} <- [current, previous] do
        %{
          messages: messages(scope, from, to),
          activeUsers: active_users(scope, from, to),
          avgDailyActive: avg_daily_active(scope, from, to),
          newMembers: new_members(scope, from, to),
          directMessages: if(scope == :all, do: direct_messages(from, to)),
          voiceMinutes: voice_minutes(scope, from, to),
          voiceUsers: voice_users(scope, from, to)
        }
      end

    Map.new(cur, fn {key, value} -> {key, %{value: value, previous: prev[key]}} end)
  end

  defp messages(scope, from, to) do
    {where, params} = server_filter(scope, "server_id", 3)
    one("SELECT coalesce(sum(messages), 0) FROM analytics_channel_days WHERE day BETWEEN $1 AND $2 #{where}", [from, to | params])
  end

  defp active_users(scope, from, to) do
    {where, params} = server_filter(scope, "scope_id", 3)
    one("SELECT count(DISTINCT user_id) FROM analytics_user_days WHERE day BETWEEN $1 AND $2 #{where}", [from, to | params])
  end

  # Mean of each day's distinct active people (days with nobody count as zero).
  defp avg_daily_active(scope, from, to) do
    {where, params} = server_filter(scope, "scope_id", 3)

    total =
      one(
        """
        SELECT coalesce(sum(n), 0) FROM (
          SELECT count(DISTINCT user_id) AS n FROM analytics_user_days
          WHERE day BETWEEN $1 AND $2 #{where} GROUP BY day
        ) per_day
        """,
        [from, to | params]
      )

    Float.round(total / (Date.diff(to, from) + 1), 1)
  end

  defp new_members(:all, from, to),
    do: one("SELECT coalesce(sum(signups), 0) FROM analytics_global_days WHERE day BETWEEN $1 AND $2", [from, to])

  defp new_members({:server, id}, from, to),
    do: one("SELECT coalesce(sum(joins), 0) FROM analytics_server_days WHERE day BETWEEN $1 AND $2 AND server_id = $3", [from, to, id])

  defp voice_minutes(scope, from, to) do
    {where, params} = server_filter(scope, "server_id", 3)
    seconds = one("SELECT coalesce(sum(seconds), 0) FROM analytics_voice_days WHERE day BETWEEN $1 AND $2 #{where}", [from, to | params])
    div(seconds, 60)
  end

  defp voice_users(scope, from, to) do
    {where, params} = server_filter(scope, "server_id", 3)
    one("SELECT count(DISTINCT user_id) FROM analytics_voice_days WHERE day BETWEEN $1 AND $2 #{where}", [from, to | params])
  end

  defp direct_messages(from, to),
    do: one("SELECT coalesce(sum(direct_messages), 0) FROM analytics_global_days WHERE day BETWEEN $1 AND $2", [from, to])

  # ---------------------------------------------------------------------------
  # Series
  # ---------------------------------------------------------------------------

  # One entry per day of the period, zero-filled.
  defp daily(scope, from, to) do
    {channel_where, params} = server_filter(scope, "server_id", 3)
    {user_where, _} = server_filter(scope, "scope_id", 3)

    {members_sql, members_join} =
      case scope do
        :all ->
          {"coalesce(g.signups, 0), coalesce(g.direct_messages, 0)",
           "LEFT JOIN analytics_global_days g ON g.day = d.day"}

        {:server, _} ->
          {"coalesce(sd.joins, 0), NULL::bigint",
           "LEFT JOIN analytics_server_days sd ON sd.day = d.day AND sd.server_id = $3"}
      end

    Repo.query!(
      """
      SELECT d.day::date, coalesce(m.messages, 0), coalesce(u.users, 0), #{members_sql}, coalesce(vd.seconds, 0), coalesce(vd.people, 0)
      FROM generate_series($1::date, $2::date, interval '1 day') AS d(day)
      LEFT JOIN (
        SELECT day, sum(messages) AS messages FROM analytics_channel_days
        WHERE day BETWEEN $1 AND $2 #{channel_where} GROUP BY day
      ) m ON m.day = d.day
      LEFT JOIN (
        SELECT day, count(DISTINCT user_id) AS users FROM analytics_user_days
        WHERE day BETWEEN $1 AND $2 #{user_where} GROUP BY day
      ) u ON u.day = d.day
      LEFT JOIN (
        SELECT day, sum(seconds) AS seconds, count(DISTINCT user_id) AS people FROM analytics_voice_days
        WHERE day BETWEEN $1 AND $2 #{channel_where} GROUP BY day
      ) vd ON vd.day = d.day
      #{members_join}
      ORDER BY d.day
      """,
      [from, to | params]
    ).rows
    |> Enum.map(fn [day, messages, users, new_members, dms, voice_seconds, voice_people] ->
      %{
        date: day,
        messages: int(messages),
        activeUsers: int(users),
        newMembers: int(new_members),
        directMessages: dms && int(dms),
        voiceMinutes: div(int(voice_seconds), 60),
        voiceUsers: int(voice_people)
      }
    end)
  end

  # Messages by weekday (1 = Monday … 7 = Sunday) and hour (0–23), only the cells with any.
  defp heatmap(scope, from, to) do
    {where, params} = server_filter(scope, "scope_id", 3)

    Repo.query!(
      """
      SELECT EXTRACT(ISODOW FROM day)::int, hour, sum(messages)
      FROM analytics_hour_days WHERE day BETWEEN $1 AND $2 #{where}
      GROUP BY 1, 2 ORDER BY 1, 2
      """,
      [from, to | params]
    ).rows
    |> Enum.map(fn [weekday, hour, count] -> %{weekday: weekday, hour: hour, messages: int(count)} end)
  end

  # Minutes in voice by weekday (1 = Monday … 7 = Sunday) and local hour, only the cells with any.
  defp voice_heatmap(scope, from, to) do
    {where, params} = server_filter(scope, "server_id", 3)

    Repo.query!(
      """
      SELECT EXTRACT(ISODOW FROM day)::int, hour, sum(seconds)
      FROM analytics_voice_hour_days WHERE day BETWEEN $1 AND $2 #{where}
      GROUP BY 1, 2 ORDER BY 1, 2
      """,
      [from, to | params]
    ).rows
    |> Enum.map(fn [weekday, hour, secs] -> %{weekday: weekday, hour: hour, minutes: div(int(secs), 60)} end)
  end

  # ---------------------------------------------------------------------------
  # Rankings
  # ---------------------------------------------------------------------------

  defp top_channels(scope, from, to) do
    {where, params} = server_filter(scope, "cd.server_id", 3)

    Repo.query!(
      """
      SELECT cd.channel_id, c.name, s.name, sum(cd.messages) AS n
      FROM analytics_channel_days cd
      LEFT JOIN channels c ON c.id = cd.channel_id
      LEFT JOIN servers s ON s.id = cd.server_id
      WHERE cd.day BETWEEN $1 AND $2 #{where}
      GROUP BY cd.channel_id, c.name, s.name
      ORDER BY n DESC LIMIT #{@top}
      """,
      [from, to | params]
    ).rows
    |> Enum.map(fn [id, name, server, n] ->
      %{id: uuid(id), name: name, server: server, deleted: is_nil(name), messages: int(n)}
    end)
  end

  defp top_voice_channels(scope, from, to) do
    {where, params} = server_filter(scope, "vd.server_id", 3)

    Repo.query!(
      """
      SELECT vd.channel_id, c.name, s.name, sum(vd.seconds) AS secs, count(DISTINCT vd.user_id)
      FROM analytics_voice_days vd
      LEFT JOIN channels c ON c.id = vd.channel_id
      LEFT JOIN servers s ON s.id = vd.server_id
      WHERE vd.day BETWEEN $1 AND $2 #{where}
      GROUP BY vd.channel_id, c.name, s.name
      ORDER BY secs DESC LIMIT #{@top}
      """,
      [from, to | params]
    ).rows
    |> Enum.map(fn [id, name, server, secs, people] ->
      %{id: uuid(id), name: name, server: server, deleted: is_nil(name), minutes: div(int(secs), 60), people: int(people)}
    end)
  end

  defp top_voice_users(scope, from, to) do
    {where, params} = server_filter(scope, "vd.server_id", 3)

    Repo.query!(
      """
      SELECT vd.user_id, u.id IS NULL, u.display_name, u.username, u.avatar_url, sum(vd.seconds) AS secs, count(DISTINCT vd.day)
      FROM analytics_voice_days vd
      LEFT JOIN users u ON u.id = vd.user_id
      WHERE vd.day BETWEEN $1 AND $2 #{where}
      GROUP BY vd.user_id, u.id, u.display_name, u.username, u.avatar_url
      ORDER BY secs DESC LIMIT #{@top}
      """,
      [from, to | params]
    ).rows
    # A person whose account is gone keeps their time, without a name.
    |> Enum.map(fn [id, gone, display_name, username, avatar, secs, days] ->
      %{
        id: uuid(id),
        displayName: display_name || username,
        deleted: gone,
        avatarUrl: avatar,
        minutes: div(int(secs), 60),
        activeDays: int(days)
      }
    end)
  end

  defp top_users(scope, from, to) do
    {where, params} = server_filter(scope, "ud.scope_id", 3)

    Repo.query!(
      """
      SELECT ud.user_id, u.display_name, u.username, u.avatar_url, sum(ud.messages) AS n, count(DISTINCT ud.day)
      FROM analytics_user_days ud
      LEFT JOIN users u ON u.id = ud.user_id
      WHERE ud.day BETWEEN $1 AND $2 #{where}
      GROUP BY ud.user_id, u.display_name, u.username, u.avatar_url
      ORDER BY n DESC LIMIT #{@top}
      """,
      [from, to | params]
    ).rows
    |> Enum.map(fn [id, display_name, username, avatar, n, days] ->
      %{
        id: uuid(id),
        displayName: display_name || username,
        avatarUrl: avatar,
        messages: int(n),
        activeDays: int(days)
      }
    end)
  end

  defp top_servers(from, to) do
    Repo.query!(
      """
      WITH ranked AS (
        SELECT server_id, sum(messages) AS n FROM analytics_channel_days
        WHERE day BETWEEN $1 AND $2 GROUP BY server_id ORDER BY n DESC LIMIT #{@top}
      )
      SELECT r.server_id, s.name, s.icon_url, r.n,
        (SELECT count(DISTINCT user_id) FROM analytics_user_days ud
          WHERE ud.scope_id = r.server_id AND ud.day BETWEEN $1 AND $2),
        (SELECT count(*) FROM server_members sm WHERE sm.server_id = r.server_id AND sm.hidden = false)
      FROM ranked r LEFT JOIN servers s ON s.id = r.server_id
      ORDER BY r.n DESC
      """,
      [from, to]
    ).rows
    |> Enum.map(fn [id, name, icon, n, active, members] ->
      %{id: uuid(id), name: name, iconUrl: icon, deleted: is_nil(name), messages: int(n), activeUsers: int(active), members: int(members)}
    end)
  end

  # Play time is a running total per person (no history): the period does not apply.
  defp top_games(scope) do
    base =
      from g in "user_games",
        group_by: g.name,
        order_by: [desc: sum(g.total_seconds)],
        limit: @top,
        select: %{name: g.name, totalSeconds: sum(g.total_seconds), players: count(g.user_id, :distinct)}

    query =
      case scope do
        :all ->
          base

        {:server, id} ->
          server_id = Ecto.UUID.load!(id)

          from g in base,
            join: sm in "server_members",
            on: sm.user_id == g.user_id and sm.server_id == type(^server_id, Ecto.UUID) and sm.hidden == false
      end

    Repo.all(query) |> Enum.map(&%{&1 | totalSeconds: int(&1.totalSeconds)})
  end

  # ---------------------------------------------------------------------------
  # Snapshot
  # ---------------------------------------------------------------------------

  defp totals(:all) do
    %{
      users: Repo.aggregate(User, :count),
      servers: Repo.aggregate(Server, :count),
      textChannels: Repo.aggregate(from(c in Channel, where: c.type == "text"), :count),
      voiceChannels: Repo.aggregate(from(c in Channel, where: c.type == "voice"), :count),
      storage: storage(nil)
    }
  end

  defp totals({:server, id}) do
    server_id = Ecto.UUID.load!(id)

    %{
      members: Repo.aggregate(from(sm in ServerMember, where: sm.server_id == ^server_id and not sm.hidden), :count),
      textChannels: Repo.aggregate(from(c in Channel, where: c.server_id == ^server_id and c.type == "text"), :count),
      voiceChannels: Repo.aggregate(from(c in Channel, where: c.server_id == ^server_id and c.type == "voice"), :count),
      storage: storage(server_id)
    }
  end

  defp storage(server_id) do
    query = from(a in Attachment, select: {count(a.id), coalesce(sum(a.size), 0)})

    query =
      if server_id,
        do: from(a in query, join: m in assoc(a, :message), join: c in assoc(m, :channel), where: c.server_id == ^server_id),
        else: query

    {files, bytes} = Repo.one(query)
    %{files: files, bytes: int(bytes)}
  end

  # Who is connected now; with a server filter, only its members.
  defp online_summary(online, scope) do
    online =
      case scope do
        :all ->
          online

        {:server, id} ->
          ids = Enum.map(online, & &1.id)
          server_id = Ecto.UUID.load!(id)

          members =
            Repo.all(from sm in ServerMember, where: sm.server_id == ^server_id and sm.user_id in ^ids, select: sm.user_id)
            |> MapSet.new()

          Enum.filter(online, &MapSet.member?(members, &1.id))
      end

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
        |> Enum.take(50)
        |> Enum.map(fn u ->
          %{id: u.id, displayName: u.display_name, avatarUrl: u.avatar_url, status: u.status, inVoice: u.in_voice}
        end)
    }
  end

  # ---------------------------------------------------------------------------
  # Helpers
  # ---------------------------------------------------------------------------

  # `AND <column> = $n` for one server; nothing for the whole platform.
  defp server_filter(:all, _column, _n), do: {"", []}
  defp server_filter({:server, id}, column, n), do: {"AND #{column} = $#{n}", [id]}

  defp one(sql, params) do
    %{rows: [[value]]} = Repo.query!(sql, params)
    num(value)
  end

  defp num(%Decimal{} = d), do: Decimal.to_integer(Decimal.round(d))
  defp num(value) when is_float(value), do: value
  defp num(nil), do: 0
  defp num(value), do: value

  defp int(%Decimal{} = d), do: Decimal.to_integer(Decimal.round(d))
  defp int(nil), do: 0
  defp int(value) when is_integer(value), do: value
  defp int(value) when is_float(value), do: round(value)

  defp uuid(nil), do: nil
  defp uuid(<<_::128>> = raw), do: Ecto.UUID.load!(raw)
  defp uuid(other), do: other
end
