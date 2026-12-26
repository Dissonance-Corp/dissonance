defmodule Dissonance.Billing.Webhooks.Worker do
  @moduledoc """
  Processes the payment provider's events that wait (`Dissonance.Billing.Webhooks.process_due/1`):
  every few seconds, and at once when the endpoint records one (`nudge/0`). Does nothing
  where billing sells nothing.
  """

  use GenServer
  require Logger

  @interval_ms 5_000

  def start_link(opts \\ []), do: GenServer.start_link(__MODULE__, opts, name: __MODULE__)

  @doc "An event was just recorded: process it now instead of at the next tick."
  def nudge, do: GenServer.cast(__MODULE__, :nudge)

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    if interval != :manual, do: Process.send_after(self(), :tick, interval)
    {:ok, %{interval: interval}}
  end

  @impl true
  def handle_info(:tick, %{interval: interval} = state) do
    run()
    Process.send_after(self(), :tick, interval)
    {:noreply, state}
  end

  @impl true
  # In the tests the events are processed by hand, inside the test's own transaction.
  def handle_cast(:nudge, %{interval: :manual} = state), do: {:noreply, state}

  def handle_cast(:nudge, state) do
    run()
    {:noreply, state}
  end

  defp run do
    if Dissonance.Billing.selling?(), do: Dissonance.Billing.Webhooks.process_due()
  rescue
    error -> Logger.warning("[Billing] webhook tick failed: #{Exception.message(error)}")
  end
end
