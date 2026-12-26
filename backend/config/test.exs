import Config

config :dissonance, ecto_repos: [Dissonance.Repo]

config :dissonance, DissonanceWeb.Endpoint,
  http: [ip: {127, 0, 0, 1}, port: 4002],
  secret_key_base:
    "test_secret_key_base_at_least_64_bytes_long_for_testing_only_do_not_use_in_prod",
  server: false

config :dissonance, Dissonance.Repo,
  username: System.get_env("POSTGRES_USER", "dissonance"),
  password: System.get_env("POSTGRES_PASSWORD", "dissonance"),
  hostname: System.get_env("POSTGRES_HOST", "postgres"),
  port: String.to_integer(System.get_env("POSTGRES_PORT", "5432")),
  database: "dissonance_test#{System.get_env("MIX_TEST_PARTITION")}",
  pool: Ecto.Adapters.SQL.Sandbox,
  pool_size: System.schedulers_online() * 2

# Push goes to the test process instead of Firebase.
config :dissonance, :push_sender, Dissonance.Push.FakeSender

# Direct calls (Dissonance.DmCalls): ring briefly, and no LiveKit to check against.
config :dissonance, dm_call_ring_ms: 200, dm_call_check_ms: 0

# The first-account setup code is not logged at startup (the Repo is sandboxed).
config :dissonance, :log_setup_code, false

# The reminder worker would touch the DB outside the SQL sandbox.
config :dissonance, Dissonance.Reminders.Worker, interval_ms: :manual
config :dissonance, Dissonance.Calendar.Worker, interval_ms: :manual
config :dissonance, Dissonance.Analytics.RollupWorker, interval_ms: :manual
config :dissonance, Dissonance.UploadSweeper, interval_ms: :manual
config :dissonance, Dissonance.ClipExpiry, interval_ms: :manual
config :dissonance, Dissonance.Inbox.Sweeper, interval_ms: :manual
config :dissonance, Dissonance.Federation.Outbox.Worker, interval_ms: :manual
config :dissonance, Dissonance.Billing.Webhooks.Worker, interval_ms: :manual
config :dissonance, Dissonance.Billing.Lifecycle, interval_ms: :manual

# The message window's cutoff (Dissonance.Plans) is computed every time, not kept in Redis.
config :dissonance, :plans_cutoff_cache_seconds, 0

# Federation off, as in a fresh install; the federation tests turn it on.
config :dissonance, Dissonance.Federation, mode: :off, domain: "a.test"
# A guest's picture is copied in the request, not in a task outside the SQL sandbox.
config :dissonance, :federation_avatar_async, false
# The same for the files of messages across instances (Dissonance.Federation.DirectFiles).
config :dissonance, :federation_files_async, false
config :dissonance, :federation_typing_async, false
config :dissonance, :federation_presence_async, false
config :dissonance, :federation_calls_async, false
config :dissonance, :federation_notify_async, false
config :dissonance, :federation_calls_check_ms, :manual
config :dissonance, :private_attachments_backfill, false
# LiveKit's server API is answered by a stand-in, per test (test/support/fake_livekit.ex).
config :dissonance, :livekit_req_options, plug: Dissonance.FakeLiveKit
# A Cast viewer leaves as soon as its person does: no wait for a reconnection.
config :dissonance, :cast_leave_grace_ms, 0

# E-mail goes to the test process (Swoosh.TestAssertions); links point at a fixed host.
config :swoosh, :api_client, false
config :dissonance, Dissonance.Mailer, adapter: Swoosh.Adapters.Test
config :dissonance, :mail_retry_backoff_ms, []
config :dissonance, :resend_webhook_secret, "whsec_" <> Base.encode64("test-webhook-secret-key-123456")
config :dissonance, :public_url, "https://dissonance.test"
config :dissonance, :mail_async, false
# The calendar tells a whole invited server in the call, not in a task outside the SQL sandbox.
config :dissonance, :calendar_async, false
config :dissonance, :inbox_async, false
config :dissonance, :private_attachments_async, false
# Voice moderation asks LiveKit in a task; inline here, as above.
config :dissonance, :voice_async, false

# Uploads in tests have no S3 copy; StorageS3Test turns it on against a local server.
config :dissonance, :s3_mirror, false

# Every test request comes from 127.0.0.1: per-IP auth limits would trip.
config :dissonance, DissonanceWeb.AuthRateLimit,
  login_per_minute: 100_000,
  register_per_10_minutes: 100_000,
  recovery_per_10_minutes: 100_000,
  code_per_10_minutes: 100_000

# Per-user limits out of the way (tests send many messages in a row); counters local, so
# nothing outlives a run. `RateLimitTest` lowers them and turns Redis on.
config :dissonance, Dissonance.RateLimit,
  redis: false,
  message: {100_000, 10_000},
  edit: {100_000, 60_000},
  reaction: {100_000, 10_000},
  friend_request: {100_000, 3_600_000},
  upload: {100_000, 60_000},
  server_create: {100_000, 3_600_000},
  invite_create: {100_000, 3_600_000},
  e2ee_claim: {100_000, 60_000},
  e2ee_commit: {100_000, 60_000},
  e2ee_enable: {100_000, 3_600_000},
  e2ee_backup: {100_000, 60_000},
  federation_request: {100_000, 60_000},
  guest_session: {100_000, 60_000}

# Link previews: off (test messages have links; no network). LinkPreviewsTest turns them on
# against a local server, which needs private addresses allowed.
config :dissonance, Dissonance.LinkPreviews, enabled: false

config :logger, level: :warning
config :phoenix, :plug_init_mode, :runtime
