defmodule DissonanceWeb.OriginCheck do
  @moduledoc """
  Refuses a request that changes something (POST, PUT, PATCH, DELETE) when a browser says
  it came from another site: its `Origin` header is not the app's address.

  The web app signs in with a session cookie, and a browser attaches cookies to requests
  that other sites start. `SameSite=Lax` already keeps the cookie off most of them (a
  cross-site `fetch` or a form POST); this check covers what Lax lets through, such as
  another subdomain of the same site, and stops a cross-site form from signing a victim in
  as the attacker (login CSRF). Browsers always send `Origin` on these requests and a page
  can't change it.

  Requests without `Origin` go through: the desktop apps, `curl`, the release workflow
  and the e-mail webhook aren't browsers, and they authenticate with a token or a
  signature, not a cookie.

  Allowed origins: `FRONTEND_URL` and the same domain with and without "www." (the bare
  domain serves the same site), the same list the socket's `check_origin` uses. Read on
  each request: in a release this module is compiled when the image is built.
  """

  import Plug.Conn

  @unsafe ~w(POST PUT PATCH DELETE)

  def init(opts), do: opts

  def call(%Plug.Conn{method: method} = conn, _opts) when method in @unsafe do
    case get_req_header(conn, "origin") do
      [] ->
        conn

      [origin | _] ->
        if allowed?(origin) or receiver?(conn, origin) or peer_with_token?(conn, origin),
          do: conn,
          else: refuse(conn)
    end
  end

  def call(conn, _opts), do: conn

  @doc """
  True for the paths the Cast Receiver calls. Its page lives on another origin (`CAST_RECEIVER_URL`) and
  authenticates with its own bearer token, never the cookie, so those paths accept that origin and no
  other; the rest of the API still refuses it.
  """
  def receiver_path?(%Plug.Conn{path_info: ["api", "screen-cast", "receiver" | _]}), do: true
  def receiver_path?(_conn), do: false

  defp receiver?(conn, origin) do
    receiver_path?(conn) and normalize(origin) == Dissonance.ScreenCast.receiver_origin()
  end

  # A page of another instance's web app (docs/federation.md 7.4): only with a guest session's
  # token in `Authorization`. `AuthPlug` never reads the cookie for such a page, so it can't act
  # as one of this instance's own people. Any `Authorization` header was enough before, which
  # let such a page reach the routes that need no session (signing in, registering) at all.
  defp peer_with_token?(conn, origin) do
    peer?(origin) and guest_bearer?(conn)
  end

  defp guest_bearer?(conn) do
    with ["Bearer " <> token] <- get_req_header(conn, "authorization"),
         {:ok, user} <- Dissonance.Accounts.get_user_by_session_token(String.trim(token)) do
      Dissonance.Accounts.User.guest?(user)
    else
      _ -> false
    end
  end

  @doc "True when `origin` is the web app of an instance this one talks to."
  def peer?(origin) when is_binary(origin),
    do: normalize(origin) in Dissonance.Federation.Peers.web_origins()

  def peer?(_), do: false

  @doc """
  True when a request comes from a browser page that is not this instance's app: its cookie
  must not sign it in (`AuthPlug`).
  """
  def foreign?(conn) do
    case get_req_header(conn, "origin") do
      [origin | _] -> not allowed?(origin)
      [] -> false
    end
  end

  @doc """
  The guest socket's `check_origin` (`DissonanceWeb.GuestSocket`): this instance's pages, or
  another instance's web app it talks to.
  """
  def socket_origin?(%URI{scheme: scheme, host: host, port: port}) when is_binary(host) do
    origin = origin(scheme, host, port)
    origin in allowed_origins() or origin in Dissonance.Federation.Peers.web_origins()
  end

  def socket_origin?(_), do: false

  @doc "True when `origin` (scheme://host[:port]) is one of the app's addresses."
  def allowed?(origin) when is_binary(origin), do: normalize(origin) in allowed_origins()
  def allowed?(_), do: false

  @doc "The app's origins, from `FRONTEND_URL`."
  def allowed_origins do
    frontend = URI.parse(System.get_env("FRONTEND_URL") || "http://localhost:5173")
    bare = String.replace_prefix(frontend.host || "", "www.", "")

    # In development the same server answers on localhost and 127.0.0.1.
    loopback =
      if frontend.host in ["localhost", "127.0.0.1"], do: ["localhost", "127.0.0.1"], else: []

    ([frontend.host, bare, "www." <> bare] ++ loopback)
    |> Enum.uniq()
    |> Enum.map(&origin(frontend.scheme, &1, frontend.port))
  end

  defp normalize(origin) do
    case URI.parse(String.trim(origin)) do
      %URI{scheme: scheme, host: host, port: port} when is_binary(scheme) and is_binary(host) ->
        origin(scheme, host, port)

      _ ->
        nil
    end
  end

  # Lowercase, with the port only when it isn't the scheme's default.
  defp origin(scheme, host, port) do
    scheme = String.downcase(scheme || "http")
    base = scheme <> "://" <> String.downcase(host)
    if port in [nil, URI.default_port(scheme)], do: base, else: "#{base}:#{port}"
  end

  defp refuse(conn) do
    Dissonance.Security.record(:refused, DissonanceWeb.ClientIP.get(conn))

    conn
    |> put_resp_content_type("application/json")
    |> send_resp(403, ~s({"error":"cross_origin_request"}))
    |> halt()
  end
end
