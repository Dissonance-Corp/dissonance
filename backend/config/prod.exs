import Config

# Production: an Elixir release built by the Dockerfile's `prod` target and started with
# `bin/dissonance start` (see rel/start.sh). Everything that comes from the server's
# environment (database, secrets, origins) is read at startup in config/runtime.exs.

config :dissonance, DissonanceWeb.Endpoint,
  # Errors answer with the plain JSON error, never Phoenix's debug page (stack trace,
  # code, request details); no code reloading.
  debug_errors: false,
  code_reloader: false

# The session cookie only goes over HTTPS (the VPS's Caddy terminates TLS).
config :dissonance, :secure_session_cookie, true

# The backend doesn't start with LiveKit's development key or secret, or a short secret
# (Dissonance.LiveKit.Credentials): with them anyone could join any call.
config :dissonance, :require_livekit_credentials, true

config :logger, level: :info
