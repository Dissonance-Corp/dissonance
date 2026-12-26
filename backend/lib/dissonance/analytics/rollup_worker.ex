defmodule Dissonance.Analytics.RollupWorker do
  @moduledoc """
  Keeps the BI aggregates (`Dissonance.Analytics.Rollup`) up to date.

  Every tick: today and yesterday are rebuilt (yesterday too, so the last minutes before midnight
  and late deletions land), then up to `@backfill_per_tick` older days are rolled up, newest first,
  until the first day with data. A fresh install with years of history fills in over a few ticks
  without one long query.

  Only one node works at a time: the tick runs under a Postgres advisory lock, and a node that
  does not get it skips the tick.
  """

  use GenServer

  require Logger

  alias Dissonance.Analytics.Rollup
  alias Dissonance.Repo

  @interval_ms 5 * 60_000
  @backfill_per_tick 31
  # Any fixed number, the same on every node.
  @lock_key 7_314_220_551

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: Keyword.get(opts, :name, __MODULE__))
  end

  @doc "Runs one tick now (tests, and an admin who wants fresh numbers). `{:ok, days}` or `:busy`."
  def run_once(opts \\ []) do
    per_tick = Keyword.get(opts, :backfill_per_tick, @backfill_per_tick)

    Repo.transaction(
      fn ->
        case Repo.query!("SELECT pg_try_advisory_xact_lock($1)", [@lock_key]) do
          %{rows: [[true]]} -> refresh(per_tick)
          _ -> Repo.rollback(:busy)
        end
      end,
      timeout: :timer.minutes(4)
    )
    |> case do
      {:ok, days} -> {:ok, days}
      {:error, :busy} -> :busy
    end
  end

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    # `:manual` (tests) never schedules ticks. The first one comes soon after boot.
    if interval != :manual, do: Process.send_after(self(), :tick, 10_000)
    {:ok, %{interval: interval}}
  end

  @impl true
  def handle_info(:tick, %{interval: interval} = state) do
    tick()
    Process.send_after(self(), :tick, interval)
    {:noreply, state}
  end

  defp tick do
    run_once()
  rescue
    error ->
      # The database may be away (boot, a restart): the next tick tries again.
      Logger.warning("analytics rollup tick failed", error: Exception.message(error))
      :error
  end

  # Today and yesterday, the days missed while no node was running, then the next stretch of
  # history. Returns the days rolled up.
  defp refresh(per_tick) do
    Dissonance.Analytics.VoiceSessions.close_stale()
    today = Rollup.today()
    yesterday = Date.add(today, -1)
    Enum.each([today, yesterday], &Rollup.refresh_day/1)

    # Down for a while: the days between the last finished one and yesterday, oldest first and a
    # stretch per tick; "refreshed through" moves only as far as this tick got.
    gap =
      case Rollup.state("refreshed_through") do
        %Date{} = through ->
          from = Date.add(through, 1)
          to = Date.add(yesterday, -1)
          if Date.compare(from, to) == :gt, do: [], else: Date.range(from, to) |> Enum.take(per_tick)

        nil ->
          []
      end

    Enum.each(gap, &Rollup.refresh_day/1)
    caught_up = gap == [] or Date.compare(List.last(gap), Date.add(yesterday, -1)) != :lt
    Rollup.put_state("refreshed_through", if(caught_up, do: yesterday, else: List.last(gap)))

    backfill =
      case Rollup.first_day() do
        nil ->
          []

        first ->
          # Everything from `backfilled_from` up to yesterday is done; continue just before it.
          next = Date.add(Rollup.state("backfilled_from") || yesterday, -1)

          if Date.compare(next, first) == :lt do
            []
          else
            stop = Enum.max([first, Date.add(next, -(per_tick - 1))], Date)
            days = Date.range(next, stop, -1) |> Enum.to_list()
            Enum.each(days, &Rollup.refresh_day/1)
            Rollup.put_state("backfilled_from", stop)
            days
          end
      end

    [today, yesterday] ++ gap ++ backfill
  end
end
