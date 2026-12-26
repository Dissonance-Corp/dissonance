import Config

# Ecto repositories
config :dissonance, ecto_repos: [Dissonance.Repo]

# Configures the endpoint
config :dissonance, DissonanceWeb.Endpoint,
  url: [host: "localhost"],
  adapter: Bandit.PhoenixAdapter,
  render_errors: [
    formats: [json: DissonanceWeb.ErrorJSON],
    layout: false
  ],
  pubsub_server: Dissonance.PubSub,
  live_view: [signing_salt: "not_used"]

# Configure JSON library
config :phoenix, :json_library, Jason

# Logged parameters hide these (any key that contains one). Phoenix logs every socket
# connection's params at info level, and the native app signs its socket in with
# `?token=<session token>`: without "token" here, live session tokens went to the log.
config :phoenix, :filter_parameters, [
  "password",
  "token",
  "secret",
  "code",
  "code_verifier",
  "challenge",
  "device"
]

# E-mail: Resend or SMTP, chosen in runtime.exs. Until RESEND_API_KEY (or SMTP_HOST) is
# set, nothing is sent. The Resend adapter talks to the API through Req.
config :swoosh, :api_client, Swoosh.ApiClient.Req
config :dissonance, Dissonance.Mailer, adapter: Dissonance.Mailer.NoDelivery
config :dissonance, :mail_from, {"Dissonance", "noreply@dissonance.com.br"}

# Configures Ecto
config :dissonance, Dissonance.Repo,
  migration_primary_key: [type: :binary_id],
  migration_foreign_key: [type: :binary_id]

# Ueberauth Google OAuth
config :ueberauth, Ueberauth,
  providers: [
    google: {Ueberauth.Strategy.Google, [
      default_scope: "openid email profile",
      callback_url: System.get_env("GOOGLE_REDIRECT_URI", "http://localhost:4000/auth/google/callback")
    ]}
  ]

config :ueberauth, Ueberauth.Strategy.Google.OAuth,
  client_id: System.get_env("GOOGLE_CLIENT_ID"),
  client_secret: System.get_env("GOOGLE_CLIENT_SECRET"),
  redirect_uri: System.get_env("GOOGLE_REDIRECT_URI", "http://localhost:4000/auth/google/callback")

# ExAws (S3 / LocalStack in dev, real S3 in prod)
# Runtime values are loaded in config/runtime.exs from env vars.
# Req: ExAws's default client is hackney, which isn't installed (mix.exs). An upload waits
# for its copy, so a bucket that doesn't answer is given up on quickly.
config :ex_aws,
  http_client: ExAws.Request.Req,
  req_opts: [connect_options: [timeout: 5_000]],
  retries: [max_attempts: 2, base_backoff_in_ms: 10, max_backoff_in_ms: 10_000],
  access_key_id: System.get_env("S3_ACCESS_KEY", "dissonance_local"),
  secret_access_key: System.get_env("S3_SECRET_KEY", "dissonance_local_secret")

import_config "#{config_env()}.exs"
