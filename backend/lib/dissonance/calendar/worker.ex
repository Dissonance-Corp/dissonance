defmodule Dissonance.Calendar.Worker do
  @moduledoc """
  Every `@interval_ms`: polls with a date whose time ran out become calendar events
  (`Dissonance.Calendar.schedule_poll/2`), and the reminders that are due go out. State lives in
  Postgres, so a restart loses nothing: what is overdue is handled on the next tick.
  """

  use GenServer

  require Logger

  alias Dissonance.{Calendar, Polls}

  @interval_ms 30_000

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: Keyword.get(opts, :name, __MODULE__))
  end

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    # `:manual` (tests) never schedules ticks: they call `run/1`.
    if interval != :manual, do: schedule(interval)
    {:ok, %{interval: interval}}
  end

  @impl true
  def handle_info(:tick, %{interval: interval} = state) do
    run()
    schedule(interval)
    {:noreply, state}
  end

  defp schedule(interval), do: Process.send_after(self(), :tick, interval)

  @doc "One pass: ended polls into calendars, then the due reminders."
  def run(now \\ DateTime.utc_now()) do
    Enum.each(Calendar.expired_polls(now), fn poll ->
      if Calendar.schedule_poll(poll, now), do: Polls.broadcast(poll.id)
    end)

    Enum.each(Calendar.claim_reminders(now), fn {lead, event, user_id} ->
      Calendar.remind(lead, event, user_id)
    end)

    :ok
  rescue
    error ->
      # The database may be unavailable (e.g. during boot): next tick.
      Logger.warning("calendar worker tick failed", error: Exception.message(error))
      :error
  end
end
