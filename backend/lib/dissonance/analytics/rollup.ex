defmodule Dissonance.Analytics.Rollup do
  @moduledoc """
  Daily aggregates for the admin BI: one (local) day of the raw tables boiled down to a few small
  tables, so the dashboard costs the same with a thousand messages or a billion.

  | Table | One row per |
  | --- | --- |
  | `analytics_channel_days` | day × channel: messages |
  | `analytics_user_days` | day × scope × author: messages (scope = server, or `dm_scope/0`) |
  | `analytics_hour_days` | day × scope × hour: messages |
  | `analytics_server_days` | day × server: people who joined |
  | `analytics_global_days` | day: direct messages, sign-ups |
  | `analytics_voice_days` | day × voice channel × person: seconds in the call (`voice_sessions`) |
  | `analytics_voice_hour_days` | day × server × hour: seconds in voice (`voice_sessions`) |

  `refresh_day/1` rebuilds one day from scratch (delete, then insert), so running it again is
  harmless. `Dissonance.Analytics.RollupWorker` keeps today and yesterday fresh and fills in the
  past. Days are local days in America/Sao_Paulo, the same as the dashboard has always used.

  Only counts, authors and times are read: message content never is. Deleted messages and system
  lines are not counted. A day already rolled up keeps its numbers when a message is deleted later.
  """

  alias Dissonance.Repo

  @tz "America/Sao_Paulo"
  # Not a real server: the scope of direct messages in the per-scope tables.
  @dm_scope "00000000-0000-0000-0000-000000000000"

  @tables ~w(analytics_channel_days analytics_user_days analytics_hour_days analytics_server_days analytics_global_days analytics_voice_days analytics_voice_hour_days)

  @doc "The scope id used for direct messages in `analytics_user_days` and `analytics_hour_days`."
  def dm_scope, do: @dm_scope

  @doc "Today, in the dashboard's time zone."
  def today do
    %{rows: [[day]]} = Repo.query!("SELECT (now() AT TIME ZONE '#{@tz}')::date")
    day
  end

  @doc "The first local day with anything to roll up, or nil on an empty database."
  def first_day do
    %{rows: [[day]]} =
      Repo.query!("""
      SELECT (min(t) AT TIME ZONE 'UTC' AT TIME ZONE '#{@tz}')::date FROM (
        SELECT min(inserted_at) AS t FROM messages
        UNION ALL SELECT min(inserted_at) FROM direct_messages
        UNION ALL SELECT min(inserted_at) FROM users
        UNION ALL SELECT min(inserted_at) FROM server_members
      ) firsts
      """)

    day
  end

  @doc "Rebuilds every aggregate of local day `day` (a `Date`)."
  def refresh_day(%Date{} = day) do
    {from, to} = bounds(day)
    uuid = Ecto.UUID.dump!(@dm_scope)

    Repo.transaction(fn ->
      for table <- @tables, do: Repo.query!("DELETE FROM #{table} WHERE day = $1", [day])

      Repo.query!(
        """
        INSERT INTO analytics_channel_days (day, channel_id, server_id, messages)
        SELECT $1::date, m.channel_id, c.server_id, count(*)
        FROM messages m JOIN channels c ON c.id = m.channel_id
        WHERE m.inserted_at >= $2 AND m.inserted_at < $3
          AND m.deleted = false AND m.kind = 'user' AND c.server_id IS NOT NULL
        GROUP BY m.channel_id, c.server_id
        """,
        [day, from, to]
      )

      Repo.query!(
        """
        INSERT INTO analytics_user_days (day, scope_id, user_id, messages)
        SELECT $1::date, c.server_id, m.author_id, count(*)
        FROM messages m JOIN channels c ON c.id = m.channel_id
        WHERE m.inserted_at >= $2 AND m.inserted_at < $3
          AND m.deleted = false AND m.kind = 'user' AND c.server_id IS NOT NULL AND m.author_id IS NOT NULL
        GROUP BY c.server_id, m.author_id
        UNION ALL
        SELECT $1::date, $4::uuid, d.author_id, count(*)
        FROM direct_messages d
        WHERE d.inserted_at >= $2 AND d.inserted_at < $3 AND d.deleted = false AND d.author_id IS NOT NULL
        GROUP BY d.author_id
        """,
        [day, from, to, uuid]
      )

      Repo.query!(
        """
        INSERT INTO analytics_hour_days (day, scope_id, hour, messages)
        SELECT $1::date, c.server_id, #{local_hour("m.inserted_at")}, count(*)
        FROM messages m JOIN channels c ON c.id = m.channel_id
        WHERE m.inserted_at >= $2 AND m.inserted_at < $3
          AND m.deleted = false AND m.kind = 'user' AND c.server_id IS NOT NULL
        GROUP BY 2, 3
        UNION ALL
        SELECT $1::date, $4::uuid, #{local_hour("d.inserted_at")}, count(*)
        FROM direct_messages d
        WHERE d.inserted_at >= $2 AND d.inserted_at < $3 AND d.deleted = false
        GROUP BY 3
        """,
        [day, from, to, uuid]
      )

      Repo.query!(
        """
        INSERT INTO analytics_server_days (day, server_id, joins)
        SELECT $1::date, sm.server_id, count(*)
        FROM server_members sm
        WHERE sm.inserted_at >= $2 AND sm.inserted_at < $3 AND sm.hidden = false
        GROUP BY sm.server_id
        """,
        [day, from, to]
      )

      # The part of each stay that falls inside this day (a call past midnight counts on both days).
      # One still open counts up to now, and never more than `VoiceSessions.max_open_hours/0`.
      Repo.query!(
        """
        INSERT INTO analytics_voice_days (day, channel_id, user_id, server_id, seconds)
        SELECT $1::date, channel_id, user_id, server_id, sum(secs)::int FROM (
          SELECT v.channel_id, v.user_id, v.server_id,
            EXTRACT(EPOCH FROM (
              least(coalesce(v.left_at, least(now() AT TIME ZONE 'UTC', v.joined_at + make_interval(hours => $4))), $3)
              - greatest(v.joined_at, $2)
            )) AS secs
          FROM voice_sessions v
          WHERE v.joined_at < $3 AND (v.left_at IS NULL OR v.left_at > $2)
        ) parts
        WHERE secs > 0
        GROUP BY channel_id, user_id, server_id
        """,
        [day, from, to, Dissonance.Analytics.VoiceSessions.max_open_hours()]
      )

      # The same stays cut into the day's 24 local hours (São Paulo has no daylight saving time
      # since 2019: every local day is 24 hours from its start).
      Repo.query!(
        """
        INSERT INTO analytics_voice_hour_days (day, server_id, hour, seconds)
        SELECT $1::date, server_id, hour, sum(secs)::int FROM (
          SELECT v.server_id, h.hour,
            EXTRACT(EPOCH FROM (
              least(coalesce(v.left_at, least(now() AT TIME ZONE 'UTC', v.joined_at + make_interval(hours => $4))), $3::timestamp,
                    $2::timestamp + make_interval(hours => h.hour + 1))
              - greatest(v.joined_at, $2::timestamp + make_interval(hours => h.hour))
            )) AS secs
          FROM voice_sessions v
          CROSS JOIN generate_series(0, 23) AS h(hour)
          WHERE v.joined_at < $3 AND (v.left_at IS NULL OR v.left_at > $2)
        ) parts
        WHERE secs > 0
        GROUP BY server_id, hour
        """,
        [day, from, to, Dissonance.Analytics.VoiceSessions.max_open_hours()]
      )

      Repo.query!(
        """
        INSERT INTO analytics_global_days (day, direct_messages, signups)
        SELECT $1::date,
          (SELECT count(*) FROM direct_messages d WHERE d.inserted_at >= $2 AND d.inserted_at < $3 AND d.deleted = false),
          (SELECT count(*) FROM users u WHERE u.inserted_at >= $2 AND u.inserted_at < $3)
        """,
        [day, from, to]
      )

      :ok
    end)
  end

  @doc """
  The rollup's progress: `"backfilled_from"` (every day from it to `"refreshed_through"` is done)
  and `"refreshed_through"` (the newest finished day). nil when never set.
  """
  def state(key) when key in ["backfilled_from", "refreshed_through"] do
    case Repo.query!("SELECT day FROM analytics_rollup_state WHERE key = $1", [key]) do
      %{rows: [[day]]} -> day
      _ -> nil
    end
  end

  @doc false
  def put_state(key, %Date{} = day) when key in ["backfilled_from", "refreshed_through"] do
    Repo.query!(
      """
      INSERT INTO analytics_rollup_state (key, day) VALUES ($1, $2)
      ON CONFLICT (key) DO UPDATE SET day = EXCLUDED.day
      """,
      [key, day]
    )

    :ok
  end

  # Start (inclusive) and end (exclusive) of a local day, as the UTC times the tables store.
  defp bounds(day) do
    %{rows: [[from, to]]} =
      Repo.query!(
        """
        SELECT ($1::date::timestamp AT TIME ZONE '#{@tz}') AT TIME ZONE 'UTC',
               (($1::date + 1)::timestamp AT TIME ZONE '#{@tz}') AT TIME ZONE 'UTC'
        """,
        [day]
      )

    {from, to}
  end

  defp local_hour(column),
    do: "EXTRACT(HOUR FROM (#{column} AT TIME ZONE 'UTC' AT TIME ZONE '#{@tz}'))::smallint"
end
