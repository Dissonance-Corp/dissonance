defmodule DissonanceWeb.AuthController do
  @moduledoc """
  Handles Google OAuth 2.0 authentication via Ueberauth.

  Routes:
    GET  /auth/google           → redirects user to Google consent screen
    GET  /auth/google/callback  → receives code, creates session, sets cookie
    DELETE /auth/logout         → destroys session and clears cookie
  """

  use DissonanceWeb, :controller

  alias Dissonance.Accounts
  alias Dissonance.Accounts.NativeAuth

  plug Ueberauth

  # -------------------------------------------------------------------------
  # Request — Ueberauth handles the redirect to Google automatically
  # -------------------------------------------------------------------------

  def request(conn, _params) do
    # Ueberauth.Strategy.Google handles the redirect.
    # This action is reached only if the strategy does not redirect,
    # which should not happen in normal operation.
    conn
    |> put_status(:bad_request)
    |> json(%{error: "OAuth provider not configured"})
  end

  # -------------------------------------------------------------------------
  # Native desktop flow
  #
  # The native client opens the system browser at /auth/desktop/google. That
  # endpoint only records the "native" intent in the session and continues to
  # the normal Ueberauth request phase; the callback then hands a one-time code
  # (never a session token) back to the app, redeemed with the PKCE verifier.
  # -------------------------------------------------------------------------

  # Loopback mode (RFC 8252 + PKCE): `port`, `state` and `code_challenge` given →
  # the callback redirects to 127.0.0.1:<port> with a one-time code, redeemed at
  # POST /auth/desktop/exchange.
  def native_request(conn, %{"port" => port, "state" => state, "code_challenge" => challenge}) do
    if NativeAuth.valid_port?(port) and NativeAuth.valid_state?(state) and
         NativeAuth.valid_challenge?(challenge) do
      conn
      |> put_session(:auth_native, %{
        "port" => String.to_integer(port),
        "state" => state,
        "challenge" => challenge
      })
      |> redirect(to: "/auth/google")
    else
      conn
      |> put_status(:bad_request)
      |> json(%{error: "invalid native sign-in parameters"})
    end
  end

  # Mobile mode (Capacitor app): there is no loopback listener on a phone, so
  # `mobile=1`, `state` and `code_challenge` make the callback redirect to the
  # app's `dissonance://auth` link with a one-time code. The target is fixed
  # (never taken from the request); the code is redeemed at
  # POST /auth/desktop/session with the PKCE verifier.
  def native_request(
        conn,
        %{"mobile" => "1", "state" => state, "code_challenge" => challenge}
      ) do
    if NativeAuth.valid_state?(state) and NativeAuth.valid_challenge?(challenge) do
      conn
      |> put_session(:auth_native, %{
        "mobile" => true,
        "state" => state,
        "challenge" => challenge
      })
      |> redirect(to: "/auth/google")
    else
      conn
      |> put_status(:bad_request)
      |> json(%{error: "invalid native sign-in parameters"})
    end
  end

  # The old deep-link mode (no parameters) sent a raw 30-day session token to
  # `dissonance://auth?token=…`, where any app that registered the scheme would get it,
  # and any site could start it with a link. No client uses it any more.
  def native_request(conn, _params) do
    conn
    |> put_status(:bad_request)
    |> json(%{error: "invalid native sign-in parameters"})
  end

  # -------------------------------------------------------------------------
  # Callback — code has been exchanged, profile is in conn.assigns.ueberauth_auth
  # -------------------------------------------------------------------------

  def callback(%{assigns: %{ueberauth_failure: failure}} = conn, _params) do
    reason = failure_reason(failure)

    require Logger
    Logger.error("[AuthController] OAuth failure: #{inspect(failure)}")

    case native(conn) do
      %{} = lb ->
        conn
        |> clear_session()
        |> redirect(external: loopback_url(lb, %{"error" => reason}))

      false ->
        conn
        |> redirect(external: frontend_url() <> "/app?error=#{URI.encode(reason)}")
    end
  end

  def callback(%{assigns: %{ueberauth_auth: auth}} = conn, _params) do
    profile = %{
      google_sub: auth.uid,
      email: auth.info.email,
      display_name: auth.info.name || auth.info.email,
      avatar_url: auth.info.image
    }

    require Logger

    case {Accounts.find_or_create_user(profile), native(conn)} do
      # A suspended account gets no code and no session: the apps say so.
      {{:ok, %{suspended_at: %DateTime{}} = user}, lb} ->
        Logger.info("[AuthController] Google sign-in refused: account suspended user=#{user.email}")

        cond do
          is_map(lb) ->
            conn
            |> clear_session()
            |> redirect(external: loopback_url(lb, %{"error" => "suspended"}))

          true ->
            redirect(conn, external: frontend_url() <> "/app?error=suspended")
        end

      # Loopback: hand out a one-time code; the token is minted on exchange.
      {{:ok, user}, %{} = lb} ->
        code = NativeAuth.mint(user.id, lb["challenge"])
        Logger.info("[AuthController] Native login code issued user=#{user.email}")

        conn
        |> clear_session()
        |> redirect(external: loopback_url(lb, %{"code" => code}))

      {{:ok, user}, _} ->
        {:ok, {raw_token, _session}} =
          Accounts.create_session(user,
            user_agent: get_req_header(conn, "user-agent") |> List.first(),
            ip_address: DissonanceWeb.ClientIP.get(conn)
          )

        Logger.info("[AuthController] Login OK user=#{user.email} role=#{user.role}")

        conn
        |> put_session(:token, raw_token)
        |> configure_session(renew: true)
        |> redirect(external: frontend_url() <> "/app")

      {{:error, reason}, lb} ->
        # A new Google account where sign-up is by invite: the apps show "you don't have
        # access" for `unauthorized`.
        code = if reason == :registration_closed, do: "unauthorized", else: "server_error"

        if code == "server_error",
          do: Logger.error("[AuthController] User upsert failed: #{inspect(reason)}"),
          else: Logger.info("[AuthController] Google sign-up refused (registration by invite)")

        case lb do
          %{} ->
            conn
            |> clear_session()
            |> redirect(external: loopback_url(lb, %{"error" => code}))

          false ->
            conn
            |> redirect(external: frontend_url() <> "/app?error=#{code}")
        end
    end
  end

  # -------------------------------------------------------------------------
  # Logout
  # -------------------------------------------------------------------------

  def logout(conn, _params) do
    case get_session(conn, :token) || bearer_token(conn) do
      nil -> :ok
      token -> Accounts.delete_session(token)
    end

    conn
    |> configure_session(drop: true)
    |> send_resp(:no_content, "")
  end

  # The desktop client authenticates with `Authorization: Bearer <token>`
  # instead of the cookie session; its logout must delete that token too.
  defp bearer_token(conn) do
    case get_req_header(conn, "authorization") do
      ["Bearer " <> token] when token != "" -> String.trim(token)
      _ -> nil
    end
  end

  # -------------------------------------------------------------------------
  # Private helpers
  # -------------------------------------------------------------------------

  # false | %{"port", "state", "challenge"} (loopback) | %{"mobile", "state", "challenge"}
  # (mobile app). Set by /auth/desktop/google before the Ueberauth request phase.
  defp native(conn) do
    case get_session(conn, :auth_native) do
      %{"port" => _, "state" => _, "challenge" => _} = lb -> lb
      %{"mobile" => true, "state" => _, "challenge" => _} = mobile -> mobile
      _ -> false
    end
  end

  # The mobile app gets a fixed custom-scheme link, never a request-supplied URL.
  defp loopback_url(%{"mobile" => true, "state" => state}, params) do
    "dissonance://auth?" <> URI.encode_query(Map.put(params, "state", state))
  end

  # Always 127.0.0.1 (never a host from the request): the code can only
  # reach the machine that started the sign-in.
  defp loopback_url(%{"port" => port, "state" => state}, params) do
    "http://127.0.0.1:#{port}/callback?" <> URI.encode_query(Map.put(params, "state", state))
  end

  # Where the web app lives, from configuration only. It used to come from the request's
  # `X-Forwarded-Host`, which would make this an open redirect wherever that header reaches
  # the backend unfiltered (a backend port open to the internet, another proxy).
  #
  # The callback's own host (`GOOGLE_REDIRECT_URI`) comes first: the session cookie was just
  # set there, so the web app must open on that same host. Local hosts fall back to
  # `FRONTEND_URL` (the backend and the Vite server answer on different ports).
  defp frontend_url do
    uri = URI.parse(System.get_env("GOOGLE_REDIRECT_URI", ""))

    if is_binary(uri.host) and uri.host not in ["localhost", "127.0.0.1", "backend"] do
      port = if uri.port && uri.port not in [80, 443], do: ":#{uri.port}", else: ""
      "#{uri.scheme || "https"}://#{uri.host}#{port}"
    else
      System.get_env("FRONTEND_URL", "http://localhost:5173") |> String.trim_trailing("/")
    end
  end

  defp failure_reason(%Ueberauth.Failure{errors: [%{message: msg} | _]}), do: msg
  defp failure_reason(_), do: "oauth_error"
end
