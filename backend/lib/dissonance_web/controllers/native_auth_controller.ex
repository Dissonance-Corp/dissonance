defmodule DissonanceWeb.NativeAuthController do
  @moduledoc """
  Redeems a loopback sign-in code (see `Dissonance.Accounts.NativeAuth`):

    * POST /auth/desktop/exchange — returns a session token (native Rust client,
      which authenticates with `Authorization: Bearer`).
    * POST /auth/desktop/session — sets the session cookie (Electron desktop app,
      whose window loads the web app and so authenticates like a browser).
  """

  use DissonanceWeb, :controller

  alias Dissonance.Accounts
  alias Dissonance.Accounts.NativeAuth

  def exchange(conn, %{"code" => code, "code_verifier" => verifier})
      when is_binary(code) and is_binary(verifier) do
    with {:ok, user_id} <- NativeAuth.redeem(code, verifier),
         %Accounts.User{} = user <- Accounts.get_user(user_id),
         {:ok, {raw_token, _session}} <-
           Accounts.create_session(user,
             user_agent: get_req_header(conn, "user-agent") |> List.first(),
             ip_address: DissonanceWeb.ClientIP.get(conn)
           ) do
      json(conn, %{token: raw_token, userId: user.id})
    else
      _ ->
        conn
        |> put_status(:unauthorized)
        |> json(%{error: "invalid or expired sign-in code"})
    end
  end

  def exchange(conn, _params) do
    conn |> put_status(:bad_request) |> json(%{error: "code and code_verifier are required"})
  end

  # The token never leaves the server: it goes into the signed session cookie.
  # JSON only, so a cross-site <form> (which can only send form encodings) cannot
  # make a victim's browser redeem an attacker's code (login CSRF); a cross-site
  # fetch with a JSON body needs a CORS preflight, which only FRONTEND_URL passes.
  def session(conn, %{"code" => code, "code_verifier" => verifier})
      when is_binary(code) and is_binary(verifier) do
    with :ok <- require_json(conn),
         {:ok, user_id} <- NativeAuth.redeem(code, verifier),
         %Accounts.User{} = user <- Accounts.get_user(user_id),
         {:ok, {raw_token, _session}} <-
           Accounts.create_session(user,
             user_agent: get_req_header(conn, "user-agent") |> List.first(),
             ip_address: DissonanceWeb.ClientIP.get(conn)
           ) do
      conn
      |> put_session(:token, raw_token)
      |> configure_session(renew: true)
      |> send_resp(:no_content, "")
    else
      :not_json ->
        conn |> put_status(:unsupported_media_type) |> json(%{error: "application/json required"})

      _ ->
        conn
        |> put_status(:unauthorized)
        |> json(%{error: "invalid or expired sign-in code"})
    end
  end

  def session(conn, _params) do
    conn |> put_status(:bad_request) |> json(%{error: "code and code_verifier are required"})
  end

  defp require_json(conn) do
    case get_req_header(conn, "content-type") do
      ["application/json" <> _] -> :ok
      _ -> :not_json
    end
  end
end
