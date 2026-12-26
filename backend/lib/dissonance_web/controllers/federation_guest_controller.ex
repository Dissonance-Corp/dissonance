defmodule DissonanceWeb.FederationGuestController do
  @moduledoc """
  Guests (docs/federation.md section 7): the person's home instance gives their app an identity
  token for another instance, and that instance opens a guest session with it.
  """

  use DissonanceWeb, :controller

  alias Dissonance.Federation.{Guests, Peers}

  # POST /api/federation/identity-token {audience} — home side, for a signed-in person. The
  # audience is a domain or the host of its web app (an invite link's); the answer names the
  # domain and where its web app runs, where the web sends the person with the token.
  def identity_token(conn, %{"audience" => audience}) when is_binary(audience) do
    user = conn.assigns.current_user

    with :ok <- Dissonance.RateLimit.check(:federation_identity_token, user.id) do
      token_reply(conn, Guests.identity_token(user, audience), audience)
    else
      {:error, seconds} ->
        conn
        |> put_resp_header("retry-after", to_string(seconds))
        |> put_status(:too_many_requests)
        |> json(%{error: :rate_limited})
    end
  end

  def identity_token(conn, _params),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: :invalid_domain})

  defp token_reply(conn, result, audience) do
    case result do
      {:ok, token, expires_at} ->
        domain = Peers.resolve(audience)

        json(conn, %{
          token: token,
          expiresAt: expires_at,
          domain: domain,
          web: Peers.web_of(domain)
        })

      {:error, reason} when reason in [:invalid_domain, :self] ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: reason})

      {:error, reason} ->
        conn |> put_status(:forbidden) |> json(%{error: reason})
    end
  end

  # GET /api/federation/connections — home side: the instances this person connected to.
  def connections(conn, _params),
    do: json(conn, %{data: Guests.connections(conn.assigns.current_user)})

  # PATCH /api/federation/connections/:domain {notify}: mentions on that instance notify me
  # (docs/federation.md section 10).
  def update_connection(conn, %{"domain" => domain, "notify" => notify})
      when is_boolean(notify) do
    case Dissonance.Federation.Notify.set(conn.assigns.current_user, domain, notify) do
      :ok -> json(conn, %{data: Guests.connections(conn.assigns.current_user)})
      {:error, :not_found} -> conn |> put_status(:not_found) |> json(%{error: "not_found"})
    end
  end

  def update_connection(conn, _params),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid"})

  # POST /api/federation/guest-session {token} — visited side, no session yet. The session token
  # comes back in the body only, never as a cookie: a guest session is used with
  # `Authorization: Bearer` (and the socket's `token`), so another site's page can't ride on it.
  def guest_session(conn, %{"token" => token}) when is_binary(token) do
    ip = DissonanceWeb.ClientIP.get(conn)

    with :ok <- limit(ip),
         {:ok, session_token, user, expires_at} <-
           Guests.sign_in(token,
             user_agent: get_req_header(conn, "user-agent") |> List.first(),
             ip_address: ip
           ) do
      json(conn, %{
        token: session_token,
        expiresAt: expires_at,
        user: %{
          id: user.id,
          username: user.username,
          displayName: user.display_name,
          avatarUrl: user.avatar_url,
          homeDomain: user.home_domain
        },
        # Where the person's home web app runs: the web goes back there to renew the session.
        homeWeb: Peers.web_of(user.home_domain)
      })
    else
      {:limited, seconds} ->
        conn
        |> put_resp_header("retry-after", to_string(seconds))
        |> put_status(429)
        |> json(%{error: :rate_limited, retry_after: seconds})

      {:error, :not_accepting} ->
        conn |> put_status(:not_found) |> json(%{error: :not_accepting})

      {:error, reason} when reason in [:not_allowed, :suspended, :key_changed] ->
        conn |> put_status(:forbidden) |> json(%{error: reason})

      {:error, reason} ->
        conn |> put_status(:unauthorized) |> json(%{error: reason})
    end
  end

  def guest_session(conn, _params),
    do: conn |> put_status(:unauthorized) |> json(%{error: :invalid})

  defp limit(ip) do
    case Dissonance.RateLimit.check(:guest_session, "ip:" <> to_string(ip)) do
      :ok -> :ok
      {:error, seconds} -> {:limited, seconds}
    end
  end
end
