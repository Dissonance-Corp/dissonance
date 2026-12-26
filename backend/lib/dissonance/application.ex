defmodule Dissonance.Application do
  @moduledoc false

  use Application

  @impl true
  def start(_type, _args) do
    # Production refuses LiveKit's development key and secret (see the module).
    Dissonance.LiveKit.Credentials.check!()

    children = [
      # Database
      Dissonance.Repo,

      # Empty database: print the first account's setup code (Accounts.setup_code/0)
      Supervisor.child_spec({Task, &Dissonance.Accounts.maybe_log_setup_code/0}, id: :setup_code),

      # PubSub
      {Phoenix.PubSub, name: Dissonance.PubSub},

      # Presence tracker
      DissonanceWeb.Presence,

      # Redix connection pool for Redis
      {Redix, {System.get_env("REDIS_URL", "redis://localhost:6379"), [name: :redix]}},

      # Counters for sign-in limits and per-user limits (Redis, local fallback)
      Dissonance.RateLimit,

      # What the admin's "Ataques" tab shows, and the addresses an admin blocked
      Dissonance.Security,

      # Background work tied to a request (sending the password e-mails)
      {Task.Supervisor, name: Dissonance.TaskSupervisor},

      # One-time codes for the native desktop sign-in (loopback + PKCE)
      Dissonance.Accounts.NativeAuth,

      # Launch tokens of the screen Cast already traded by a TV (each works once)
      Dissonance.ScreenCast.UsedLaunches,

      # Calls between two friends from their conversation (ringing, going on)
      Dissonance.DmCalls,

      # Fires due message reminders (state lives in Postgres)
      Dissonance.Reminders.Worker,
      Dissonance.Calendar.Worker,

      # Daily aggregates for the admin BI (Dissonance.Analytics.Rollup)
      Dissonance.Analytics.RollupWorker,

      # Deletes uploaded files nothing refers to (UPLOAD_SWEEP: report by default)
      Dissonance.UploadSweeper,

      # Deletes clips of a live a day after they were sent
      Dissonance.ClipExpiry,

      # Old inbox items go (Dissonance.Inbox.prune/1)
      Dissonance.Inbox.Sweeper,

      # Billing: processes the payment provider's events (idle where nothing is sold)
      Dissonance.Billing.Webhooks.Worker,
      # Billing: ends what is over and asks the provider about what a webhook may have missed
      Dissonance.Billing.Lifecycle,

      # Federation: delivers what waits for other instances (idle while FEDERATION is off)
      Dissonance.Federation.Outbox.Worker,
      # Federation: the files of messages across instances (what was offered to a hub, and
      # one run at a time per conversation fetching them)
      Dissonance.Federation.DirectFiles,
      # Federation: "typing" across instances, at most every few seconds per person
      Dissonance.Federation.Typing,
      # Federation: status between friends on different instances
      Dissonance.Federation.Presence,
      # Federation: calls hosted on another instance, kept for this instance's apps
      Dissonance.Federation.DirectCalls,

      # SIGNED_ATTACHMENTS on: earlier messages' attachments get their private copy, once
      Supervisor.child_spec({Task, &Dissonance.PrivateAttachments.maybe_backfill/0}, id: :private_attachments),


      # Endpoint (must be last)
      DissonanceWeb.Endpoint
    ]

    opts = [strategy: :one_for_one, name: Dissonance.Supervisor]
    result = Supervisor.start_link(children, opts)

    # Seed the first admin after the supervision tree is up
    seed_first_admin()

    result
  end

  @impl true
  def config_change(changed, _new, removed) do
    DissonanceWeb.Endpoint.config_change(changed, removed)
    :ok
  end

  # ---------------------------------------------------------------------------
  # Private
  # ---------------------------------------------------------------------------

  defp seed_first_admin do
    try do
      case Dissonance.Accounts.seed_first_admin() do
        :noop -> :ok
        :pending -> log("First admin email set; that account becomes the platform owner on first login.")
        :already_owner -> :ok
        :promoted -> log("Platform owner set.")
      end
    rescue
      e ->
        # Database may not be migrated yet in CI or first boot — log and continue.
        require Logger
        Logger.warning("seed_first_admin/0 failed (may be expected on first boot): #{inspect(e)}")
    end
  end

  defp log(msg) do
    require Logger
    Logger.info("[Dissonance.Application] #{msg}")
  end
end
