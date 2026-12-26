defmodule Dissonance.Analytics.RollupTest do
  use Dissonance.DataCase, async: false

  alias Dissonance.Accounts.User
  alias Dissonance.Analytics.{Report, Rollup, RollupWorker}
  alias Dissonance.{Channels, DirectMessaging, Messaging, Servers}
  alias Dissonance.Messaging.Message
  alias Dissonance.DirectMessaging.DirectMessage

  # A local day in the past, far from today: nothing else in the test lands on it.
  @day ~D[2026-03-10]

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "ru_#{n}@example.com", google_sub: "ru_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  # `local` is a time in America/Sao_Paulo (UTC−3 in March 2026); stored as UTC like the app does.
  defp at(row, schema, local) do
    utc = NaiveDateTime.add(local, 3 * 3600, :second)
    from(r in schema, where: r.id == ^row.id) |> Repo.update_all(set: [inserted_at: utc])
    row
  end

  defp say(channel, author, local, content \\ "oi") do
    {:ok, msg} = Messaging.create_message(%{content: content, channel_id: channel.id, author_id: author.id})
    at(msg, Message, local)
  end

  defp table(name, day \\ @day) do
    %{rows: rows, columns: cols} = Repo.query!("SELECT * FROM #{name} WHERE day = $1", [day])
    Enum.map(rows, fn row -> cols |> Enum.zip(row) |> Map.new() end)
  end

  setup do
    ana = insert_user("Ana")
    bruno = insert_user("Bruno")
    {:ok, server} = Servers.create_server(ana, %{name: "Guilda"})
    {:ok, _} = Servers.add_member(server, bruno)
    general = hd(Channels.list_channels(server))
    {:ok, raids} = Channels.create_channel(server, %{name: "raids", type: "text"})
    %{ana: ana, bruno: bruno, server: server, general: general, raids: raids}
  end

  test "counts the day's messages per channel, per author and per hour", ctx do
    say(ctx.general, ctx.ana, ~N[2026-03-10 09:15:00])
    say(ctx.general, ctx.ana, ~N[2026-03-10 09:40:00])
    say(ctx.raids, ctx.bruno, ~N[2026-03-10 21:05:00])

    {:ok, :ok} = Rollup.refresh_day(@day)

    channels = table("analytics_channel_days") |> Map.new(&{Ecto.UUID.load!(&1["channel_id"]), &1["messages"]})
    assert channels == %{ctx.general.id => 2, ctx.raids.id => 1}

    users = table("analytics_user_days") |> Map.new(&{Ecto.UUID.load!(&1["user_id"]), &1["messages"]})
    assert users == %{ctx.ana.id => 2, ctx.bruno.id => 1}

    hours = table("analytics_hour_days") |> Map.new(&{&1["hour"], &1["messages"]})
    assert hours == %{9 => 2, 21 => 1}
  end

  test "a message just after midnight UTC still belongs to the local day before", ctx do
    # 23:30 in São Paulo is 02:30 UTC of the next day.
    say(ctx.general, ctx.ana, ~N[2026-03-10 23:30:00])
    {:ok, :ok} = Rollup.refresh_day(@day)
    {:ok, :ok} = Rollup.refresh_day(Date.add(@day, 1))

    assert [%{"messages" => 1}] = table("analytics_channel_days")
    assert [] = table("analytics_channel_days", Date.add(@day, 1))
  end

  test "deleted messages and system lines are not counted", ctx do
    say(ctx.general, ctx.ana, ~N[2026-03-10 10:00:00])
    gone = say(ctx.general, ctx.ana, ~N[2026-03-10 10:01:00])
    from(m in Message, where: m.id == ^gone.id) |> Repo.update_all(set: [deleted: true])
    sys = say(ctx.general, ctx.ana, ~N[2026-03-10 10:02:00])
    from(m in Message, where: m.id == ^sys.id) |> Repo.update_all(set: [kind: "system"])

    {:ok, :ok} = Rollup.refresh_day(@day)
    assert [%{"messages" => 1}] = table("analytics_channel_days")
  end

  test "direct messages count for the platform, under their own scope", ctx do
    {:ok, conv} = DirectMessaging.get_or_create_conversation(ctx.ana.id, ctx.bruno.id)
    {:ok, dm} = DirectMessaging.create_message(conv.id, ctx.ana, %{content: "oi"})
    at(dm, DirectMessage, ~N[2026-03-10 12:00:00])

    {:ok, :ok} = Rollup.refresh_day(@day)

    assert [%{"direct_messages" => 1}] = table("analytics_global_days")
    assert [%{"scope_id" => scope}] = table("analytics_user_days")
    assert Ecto.UUID.load!(scope) == Rollup.dm_scope()
    # Not a channel message.
    assert [] = table("analytics_channel_days")
  end

  test "rebuilding a day replaces it: running twice does not double", ctx do
    say(ctx.general, ctx.ana, ~N[2026-03-10 09:00:00])
    {:ok, :ok} = Rollup.refresh_day(@day)
    {:ok, :ok} = Rollup.refresh_day(@day)
    assert [%{"messages" => 1}] = table("analytics_channel_days")

    # A new message that day shows up on the next rebuild.
    say(ctx.general, ctx.bruno, ~N[2026-03-10 09:30:00])
    {:ok, :ok} = Rollup.refresh_day(@day)
    assert [%{"messages" => 2}] = table("analytics_channel_days")
  end

  describe "worker" do
    test "rolls up today and yesterday, then the history back to the first day", ctx do
      today = Rollup.today()
      old = Date.add(today, -5)
      say(ctx.general, ctx.ana, NaiveDateTime.new!(old, ~T[12:00:00]))

      # The users and server were created today: the first day is the old message's.
      assert Rollup.first_day() == old

      {:ok, days} = RollupWorker.run_once(backfill_per_tick: 2)
      assert Date.add(today, -2) in days and Date.add(today, -3) in days
      refute old in days
      assert Rollup.state("backfilled_from") == Date.add(today, -3)

      {:ok, days} = RollupWorker.run_once(backfill_per_tick: 2)
      assert old in days
      assert Rollup.state("backfilled_from") == old

      # Done: the next ticks only refresh today and yesterday.
      assert {:ok, [^today, _yesterday]} = RollupWorker.run_once(backfill_per_tick: 2)
      assert [%{"messages" => 1}] = table("analytics_channel_days", old)
    end

    test "catches up the days missed while it was not running", _ctx do
      today = Rollup.today()
      Rollup.put_state("refreshed_through", Date.add(today, -6))
      Rollup.put_state("backfilled_from", Date.add(today, -6))

      {:ok, days} = RollupWorker.run_once(backfill_per_tick: 3)
      # Oldest first, three per tick.
      assert Enum.slice(days, 2, 3) == [Date.add(today, -5), Date.add(today, -4), Date.add(today, -3)]
      assert Rollup.state("refreshed_through") == Date.add(today, -3)

      {:ok, days} = RollupWorker.run_once(backfill_per_tick: 3)
      assert Enum.slice(days, 2, 1) == [Date.add(today, -2)]
      assert Rollup.state("refreshed_through") == Date.add(today, -1)
    end
  end

  describe "report" do
    setup ctx do
      # In the period (March 8–14) and the one before it (March 1–7).
      say(ctx.general, ctx.ana, ~N[2026-03-10 09:00:00])
      say(ctx.raids, ctx.bruno, ~N[2026-03-10 22:00:00])
      say(ctx.raids, ctx.bruno, ~N[2026-03-12 22:00:00])
      say(ctx.general, ctx.ana, ~N[2026-03-03 09:00:00])

      {:ok, other} = Servers.create_server(ctx.bruno, %{name: "Outro"})
      say(hd(Channels.list_channels(other)), ctx.bruno, ~N[2026-03-11 15:00:00])

      for day <- Date.range(~D[2026-03-01], ~D[2026-03-14]), do: {:ok, :ok} = Rollup.refresh_day(day)
      Map.put(ctx, :other, other)
    end

    test "the whole platform, compared with the period before", _ctx do
      {:ok, r} = Report.build([], from: ~D[2026-03-08], to: ~D[2026-03-14])

      assert r.period == %{from: ~D[2026-03-08], to: ~D[2026-03-14], days: 7}
      assert r.previousPeriod == %{from: ~D[2026-03-01], to: ~D[2026-03-07]}
      assert r.kpis.messages == %{value: 4, previous: 1}
      assert r.kpis.activeUsers == %{value: 2, previous: 1}
      assert length(r.daily) == 7
      assert Enum.find(r.daily, &(&1.date == ~D[2026-03-10])).messages == 2
      assert length(r.previousDaily) == 7
      assert Enum.find(r.previousDaily, &(&1.date == ~D[2026-03-03])).messages == 1
      assert [%{name: "Guilda", messages: 3}, %{name: "Outro", messages: 1}] = Enum.map(r.topServers, &Map.take(&1, [:name, :messages]))
    end

    test "one server: only its messages, people and channels", ctx do
      {:ok, r} = Report.build([], from: ~D[2026-03-08], to: ~D[2026-03-14], server_id: ctx.server.id)

      assert r.server.name == "Guilda"
      assert r.kpis.messages.value == 3
      assert r.kpis.directMessages.value == nil
      assert r.topServers == []
      assert [%{name: "raids", messages: 2}, %{messages: 1}] = r.topChannels
      assert [%{messages: 2, activeDays: 2}, %{messages: 1}] = r.topUsers
      # Tuesday March 10 at 22h: two messages that day, one at 9h and one at 22h.
      assert %{weekday: 2, hour: 22, messages: 1} in r.heatmap
    end

    test "an unknown server is not found", _ctx do
      assert {:error, :not_found} = Report.build([], server_id: Ecto.UUID.generate())
      assert {:error, :not_found} = Report.build([], server_id: "nope")
    end

    test "the period is capped at a year and put in order", _ctx do
      {:ok, r} = Report.build([], from: ~D[2026-03-14], to: ~D[2024-01-01])
      assert r.period.to == ~D[2026-03-14]
      assert r.period.days == Report.max_days()
    end

    test "only the members of the filtered server count as online", ctx do
      online = [
        %{id: ctx.ana.id, display_name: "Ana", avatar_url: nil, status: "online", in_voice: true},
        %{id: Ecto.UUID.generate(), display_name: "Fora", avatar_url: nil, status: "online", in_voice: false}
      ]

      {:ok, all} = Report.build(online, [])
      {:ok, guild} = Report.build(online, server_id: ctx.server.id)
      assert all.online.total == 2
      assert guild.online.total == 1 and guild.online.inVoice == 1
    end

    test "server search finds by name, the most active first", ctx do
      assert [%{name: "Guilda"}] = Report.search_servers("guil")
      assert Enum.map(Report.search_servers(""), & &1.id) |> Enum.member?(ctx.other.id)
      # LIKE wildcards are taken literally.
      assert [] = Report.search_servers("%_")
    end
  end
end
