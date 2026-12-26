defmodule Dissonance.Inbox.Sweeper do
  @moduledoc """
  Every hour, old inbox items go (`Dissonance.Inbox.prune/1`). One node at a time (a Postgres
  advisory lock).
  """

  use GenServer

  require Logger

  alias Dissonance.Repo

  @interval_ms 60 * 60_000
  @lock_key 7_314_220_561

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: Keyword.get(opts, :name, __MODULE__))
  end

  @doc "One run: `{:ok, deleted}`, or `:busy` (another node is running)."
  def run_once(now \\ DateTime.utc_now()) do
    Repo.transaction(fn ->
      case Repo.query!("SELECT pg_try_advisory_xact_lock($1)", [@lock_key]) do
        %{rows: [[true]]} -> Dissonance.Inbox.prune(now)
        _ -> Repo.rollback(:busy)
      end
    end)
    |> case do
      {:ok, n} -> {:ok, n}
      {:error, :busy} -> :busy
    end
  end

  @impl true
  def init(opts) do
    config = Application.get_env(:dissonance, __MODULE__, [])
    interval = Keyword.get(opts, :interval_ms) || Keyword.get(config, :interval_ms, @interval_ms)
    if interval != :manual, do: Process.send_after(self(), :sweep, interval)
    {:ok, %{interval: interval}}
  end

  @impl true
  def handle_info(:sweep, %{interval: interval} = state) do
    try do
      case run_once() do
        {:ok, n} when n > 0 -> Logger.info("[Inbox] #{n} old item(s) deleted")
        _ -> :ok
      end
    rescue
      error -> Logger.warning("[Inbox] sweep failed: #{Exception.message(error)}")
    end

    Process.send_after(self(), :sweep, interval)
    {:noreply, state}
  end
end
