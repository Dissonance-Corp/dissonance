defmodule DissonanceWeb.Endpoint do
  use Phoenix.Endpoint, otp_app: :dissonance

  # Session options
  @session_options [
    store: :cookie,
    key: System.get_env("SESSION_COOKIE_NAME") || "_dissonance_session",
    signing_salt: "dissonance_signing_salt",
    same_site: "Lax",
    http_only: true,
    # HTTPS only in production (config/prod.exs); local development is plain HTTP.
    secure: Application.compile_env(:dissonance, :secure_session_cookie, false),
    max_age: 60 * 60 * 24 * 30
  ]

  socket "/socket", DissonanceWeb.UserSocket,
    websocket: [
      connect_info: [:peer_data, :x_headers, session: @session_options],
      # The web app signs the socket in with the session cookie (no token in JavaScript).
      # Phoenix only reads that session when the page sent a CSRF token, which a single-page
      # app doesn't have; `check_origin` (config/runtime.exs, config/dev.exs) is what keeps
      # other sites' pages from opening a socket with the cookie.
      check_csrf: false,
      # The biggest real message is a game icon (64 KB, base64). No limit by default.
      max_frame_size: 1_048_576
    ],
    longpoll: false

  # A guest's web app on another instance (docs/federation.md 7.4): pages of the instances this
  # one talks to may open it, with a guest session's token only (DissonanceWeb.GuestSocket).
  # Under /socket, so every reverse proxy that forwards the socket forwards this one.
  socket "/socket/guest", DissonanceWeb.GuestSocket,
    websocket: [
      check_origin: {DissonanceWeb.OriginCheck, :socket_origin?, []},
      max_frame_size: 1_048_576
    ],
    longpoll: false

  # Counted for the admin's "Ataques" tab, and refused when an admin blocked the address.
  plug DissonanceWeb.SecurityPlug

  plug Plug.Static,
    at: "/",
    from: :dissonance,
    gzip: false,
    only: DissonanceWeb.static_paths()

  # Message attachments (`/uploads/a/`) only with a signed link that hasn't expired.
  plug DissonanceWeb.PrivateUploadPlug

  # Users' files: never run as a page on this origin (see `DissonanceWeb.UploadHeaders`).
  plug Plug.Static,
    at: "/uploads",
    from: Path.expand("priv/static/uploads"),
    gzip: false,
    headers: {DissonanceWeb.UploadHeaders, :headers, []}

  plug Plug.RequestId
  plug Plug.Telemetry, event_prefix: [:phoenix, :endpoint]

  # A body over its route's limit is refused from its Content-Length, before it is read.
  plug DissonanceWeb.RequestSizePlug

  plug Plug.Parsers,
    # JSON, forms and the text fields sent with a file stay in memory: 1 MB is far above any
    # real request.
    # `file_length` (written to disk): only the releases route gets this far with a big body
    # (RequestSizePlug); desktop installers published there (the Electron one is ~120 MB) need
    # the room.
    parsers: [
      {:urlencoded, length: 1_048_576},
      {:multipart,
       length: 1_048_576, file_length: String.to_integer(System.get_env("MAX_REQUEST_BYTES") || "314572800")},
      {:json, length: 1_048_576}
    ],
    pass: ["*/*"],
    json_decoder: Phoenix.json_library(),
    # Keeps the raw body of the e-mail provider's webhook (its signature needs it).
    body_reader: {DissonanceWeb.RawBody, :read_body, []}

  plug Plug.MethodOverride
  plug Plug.Head
  plug Plug.Session, @session_options

  # The allowed origin is read on each request: in a release this file is compiled when the
  # image is built, without the server's environment.
  plug CORSPlug,
    origin: &__MODULE__.cors_origins/1,
    methods: ["GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"],
    headers: ["Authorization", "Content-Type", "Accept", "Origin"],
    credentials: true,
    max_age: 86_400

  # Writes started by another site's page are refused (CSRF): see OriginCheck.
  plug DissonanceWeb.OriginCheck

  plug DissonanceWeb.Router

  @doc """
  Origins allowed to call the API from a browser: the web app's (`FRONTEND_URL`); for the Cast
  Receiver's own endpoints only, the Receiver's (`CAST_RECEIVER_URL`); and the web apps of the
  instances this one talks to (docs/federation.md 7.4), whose calls count only with a guest
  session's token (`OriginCheck`, `AuthPlug`).
  """
  def cors_origins(conn \\ nil) do
    app = System.get_env("FRONTEND_URL") || "http://localhost:5173"
    peers = Dissonance.Federation.Peers.web_origins()

    case conn && Dissonance.ScreenCast.receiver_origin() do
      origin when is_binary(origin) ->
        if DissonanceWeb.OriginCheck.receiver_path?(conn), do: [app, origin | peers], else: [app | peers]

      _ ->
        [app | peers]
    end
  end
end
