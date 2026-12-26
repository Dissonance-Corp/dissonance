defmodule Dissonance.Federation.Outbox.Worker do
  @moduledoc """
  Delivers the outbox every few seconds (`Dissonance.Federation.Outbox.deliver_due/0`) and
  forgets old nonces and received ids. Does nothing while federation is off.
  """

  use GenServer
  require Logger

  @interval_ms 5_000

  def start_link(opts \\ []), do: GenServer.start_link(__MODULE__, opts, name: __MODULE__)

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    if interval != :manual, do: Process.send_after(self(), :tick, interval)
    {:ok, %{interval: interval, ticks: 0}}
  end

  @impl true
  def handle_info(:tick, %{interval: interval} = state) do
    if Dissonance.Federation.enabled?() do
      run(fn -> Dissonance.Federation.Outbox.deliver_due() end)
      # About once a minute.
      if rem(state.ticks, 12) == 0, do: run(&Dissonance.Federation.Inbox.prune/0)
      # About every ten minutes: peers' cards older than an hour are read again (their name,
      # web app or keys may have changed).
      # Off the worker, so slow peers never hold up deliveries.
      if rem(state.ticks, 120) == 60 do
        Task.Supervisor.start_child(Dissonance.TaskSupervisor, fn ->
          run(&Dissonance.Federation.Peers.refresh_stale/0)
        end)
      end
    end

    Process.send_after(self(), :tick, interval)
    {:noreply, %{state | ticks: state.ticks + 1}}
  end

  defp run(fun) do
    fun.()
  rescue
    error -> Logger.warning("[Federation] outbox tick failed: #{Exception.message(error)}")
  end
end
