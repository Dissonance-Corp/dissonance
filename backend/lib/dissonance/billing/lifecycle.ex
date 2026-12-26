defmodule Dissonance.Billing.Lifecycle do
  @moduledoc """
  Once a minute: ends the trials that are over (`Dissonance.Plans.expire_trials/0`) and
  the subscriptions whose paid period is over (`Dissonance.Billing.expire_due/0`), and
  asks the payment provider about the ones a webhook may have been missed for
  (`Dissonance.Billing.reconcile_due/1`). It also stops the renewal of the subscriptions
  whose payer left the server (`Dissonance.Billing.cancel_departed/1`). Does nothing where
  the instance has no plans.
  """

  use GenServer
  require Logger

  @interval_ms 60_000

  def start_link(opts \\ []), do: GenServer.start_link(__MODULE__, opts, name: __MODULE__)

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    if interval != :manual, do: Process.send_after(self(), :tick, interval)
    say_setup()
    {:ok, %{interval: interval}}
  end

  # Once, when the instance starts: what the operator should know about charging here.
  defp say_setup do
    if Dissonance.Billing.test_mode?(),
      do:
        Logger.warning(
          "[Billing] BILLING=test: payments here are a rehearsal, no real money is charged."
        )

    case Dissonance.Billing.setup_problem() do
      nil -> :ok
      problem -> Logger.warning("[Billing] " <> problem)
    end
  rescue
    error -> Logger.warning("[Billing] could not check the setup: #{Exception.message(error)}")
  end

  @impl true
  def handle_info(:tick, %{interval: interval} = state) do
    run_once()
    Process.send_after(self(), :tick, interval)
    {:noreply, state}
  end

  @doc "What a tick does (the tests call it directly)."
  def run_once do
    # What is over ends even while nothing can be sold (the provider's key was removed, say).
    if Dissonance.Plans.billing?() do
      # The owner hears the day before a trial ends, and when it has ended.
      Enum.each(Dissonance.Plans.trials_ending(), &Dissonance.Billing.Notices.trial_ending/1)
      Enum.each(Dissonance.Plans.expire_trials(), &Dissonance.Billing.Notices.back_to_free/1)
      Dissonance.Billing.expire_due()
    end

    if Dissonance.Billing.selling?() do
      Dissonance.Billing.cancel_departed()
      Dissonance.Billing.reconcile_due()
    end
  rescue
    error -> Logger.warning("[Billing] lifecycle tick failed: #{Exception.message(error)}")
  end
end
