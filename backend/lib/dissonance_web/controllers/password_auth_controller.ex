defmodule DissonanceWeb.PasswordAuthController do
  @moduledoc """
  Username + password accounts (see `Dissonance.Accounts`):

    POST /auth/password/login       {username | email, password}
    POST /auth/password/login/verify {code}                 second step on a new device
    POST /auth/password/register    {username, password, email?, display_name?, invite_code?}
    POST /auth/password/forgot      {email}               always the same answer
    POST /auth/password/reset/check {token}               is the e-mailed link still good?
    POST /auth/password/reset       {token, password, password_confirmation}

  Login and register set the session cookie and return `{userId}` (and `serverId`, when the
  invite code was a chat server's: the account is already in it). The native apps also
  get `token` (they send it as `Authorization: Bearer`); a browser never does: it has the
  HttpOnly cookie, and a token in the JSON could be read by any script on the page.

  New device: when the password is right but this browser is not a trusted device of the
  account, login answers `202 {verification: "code"}` and e-mails a 6-digit code instead of
  opening a session (`Dissonance.Accounts.DeviceChallenge`). `login/verify` takes the code
  and only then signs in and marks the browser as trusted. Both cookies are HttpOnly.

  The native apps (no `Origin` header) send their saved device secret as `device` in the
  login body (or "" the first time). An unknown device gets the same step: login answers
  `202 {verification: "code", challenge}`, `verify` takes `{challenge, code, trust_device:
  true}`, and what would be the device cookie comes back as `deviceSecret` next to the token.
  A client that sends no `device` is treated as a new device too: no client signs in with
  the password alone. On register, a native app that sent `device` gets the code before
  its session; one that didn't is signed in (the account is new).

  Two-factor on (`Dissonance.Accounts.TwoFactor`): every client answers `202
  {verification: "totp"}` instead -- a browser keeps the step in the same cookie, the native
  apps get it as `challenge` in the answer and send it back with the code to `login/verify`.
  The code is the authenticator app's (or a backup code). A browser that passes is trusted
  for 30 days and not asked again there; the native apps keep their token.
  """
  use DissonanceWeb, :controller

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{DeviceChallenge, PasswordRecovery, TwoFactor}
  alias DissonanceWeb.{AuthRateLimit, PlanLimit, ServerController}

  @device_cookie "_dissonance_device"
  @challenge_cookie "_dissonance_login"

  # The sign-in field is called `username` for the clients that already exist; it also
  # takes an e-mail address (`email` is accepted as its own key too).
  def login(conn, %{"password" => password} = params) when is_binary(password) do
    case login_identifier(params) do
      id when is_binary(id) -> do_login(conn, id, password, params["device"])
      nil -> error(conn, :bad_request, "username and password are required")
    end
  end

  def login(conn, _), do: error(conn, :bad_request, "username and password are required")

  # Step two on a new device: the e-mailed code plus the pending-step cookie of this browser.
  def verify(conn, %{"code" => code} = params) when is_binary(code) do
    conn = fetch_cookies(conn)
    browser = browser?(conn)
    # Browsers keep the step in a cookie; the native apps send back what login gave them.
    binding = if browser, do: conn.cookies[@challenge_cookie], else: params["challenge"]

    with :ok <- AuthRateLimit.check_code(conn),
         binding when is_binary(binding) <- binding,
         {:ok, user, device_secret} <-
           DeviceChallenge.verify(binding, code,
             user_agent: get_req_header(conn, "user-agent") |> List.first(),
             trust: browser or params["trust_device"] == true
           ) do
      conn = if device_secret && browser, do: put_device_cookie(conn, device_secret), else: conn

      conn
      |> delete_resp_cookie(@challenge_cookie, cookie_opts())
      |> signed_in(user, device_secret)
    else
      :blocked ->
        error(conn, :too_many_requests, "too many attempts — wait a minute and try again")

      {:error, :invalid} ->
        Dissonance.Security.record(:login_failed, DissonanceWeb.ClientIP.get(conn))
        error(conn, :unauthorized, "that code is not right")

      {:error, reason} when reason in [:expired, :too_many] ->
        conn
        |> delete_resp_cookie(@challenge_cookie, cookie_opts())
        |> error(:gone, "that code has expired — sign in again to get a new one")

      _ ->
        error(conn, :gone, "that code has expired — sign in again to get a new one")
    end
  end

  def verify(conn, _), do: error(conn, :unauthorized, "that code is not right")

  defp login_identifier(%{"username" => id}) when is_binary(id), do: id
  defp login_identifier(%{"email" => id}) when is_binary(id), do: id
  defp login_identifier(_), do: nil

  defp do_login(conn, identifier, password, device) do
    with :ok <- account_limit(conn, identifier, device),
         {:ok, user} <- Accounts.authenticate_password(identifier, password),
         false <- Accounts.suspended?(user) do
      sign_in_or_challenge(conn, user, device)
    else
      # Said only after the right password: it doesn't tell strangers the account exists.
      true ->
        error(conn, :forbidden, "account suspended")

      :blocked ->
        Dissonance.Security.record(:throttled, DissonanceWeb.ClientIP.get(conn))

        error(
          conn,
          :too_many_requests,
          "too many attempts for this account — try again in a few minutes"
        )

      {:error, _} ->
        # A Google account that never had a password: send the setup link to its own
        # address, and say the same thing as for any wrong password -- the answer must
        # not tell whether the account exists. (Accounts with a password are never
        # mailed from here: anyone could trigger it by guessing.)
        PasswordRecovery.request(identifier, only: :setup, lang: lang(conn))
        Dissonance.Security.record(:login_failed, DissonanceWeb.ClientIP.get(conn))
        error(conn, :unauthorized, "wrong username or password")
    end
  end

  # 10 tries per account per 5 minutes, from anywhere: one account can't be brute-forced from
  # many addresses. Counted per account, so its username and e-mail share one count. A device
  # the account already trusts (the browser's device cookie, the native app's `device`) is let
  # past it: strangers guessing can't lock the owner out of their own computer or phone. The
  # per-IP limit (AuthRateLimit) still applies to everyone.
  defp account_limit(conn, identifier, device) do
    case Accounts.get_user_by_login(identifier) do
      %Accounts.User{} = user ->
        if DeviceChallenge.trusted?(user, device_secret(conn, device)),
          do: :ok,
          else: AuthRateLimit.check_account({:user, user.id})

      nil ->
        AuthRateLimit.check_account(identifier)
    end
  end

  defp device_secret(conn, device) do
    if browser?(conn), do: fetch_cookies(conn).cookies[@device_cookie], else: device
  end

  # Two-factor on: the app's code, asked of every client (a trusted browser excepted).
  defp sign_in_or_challenge(conn, user, device) do
    if TwoFactor.enabled?(user), do: totp_challenge(conn, user), else: email_challenge(conn, user, device)
  end

  defp totp_challenge(conn, user) do
    conn = fetch_cookies(conn)
    browser = browser?(conn)

    case DeviceChallenge.start_totp(user, if(browser, do: conn.cookies[@device_cookie])) do
      {:trusted, secret} ->
        conn |> put_device_cookie(secret) |> signed_in(user, secret)

      {:challenge, binding} when browser ->
        conn
        |> put_resp_cookie(@challenge_cookie, binding, cookie_opts(max_age: 600))
        |> put_status(:accepted)
        |> json(%{verification: "totp"})

      {:challenge, binding} ->
        conn |> put_status(:accepted) |> json(%{verification: "totp", challenge: binding})
    end
  end

  # A device the account does not know yet gets the e-mailed code first, whatever the client:
  # a browser (its device cookie) or anything else (the `device` it sent, or none). Before,
  # a client with no `Origin` and no `device` signed in directly, so a stolen password was
  # enough from `curl`. Native apps up to 0.9.0 don't send `device`: they now get the code step.
  defp email_challenge(conn, user, device) do
    browser = browser?(conn)
    conn = fetch_cookies(conn)
    secret = if browser, do: conn.cookies[@device_cookie], else: device

    case DeviceChallenge.start(user, secret, lang: lang(conn)) do
      {:trusted, secret} when browser ->
        conn |> put_device_cookie(secret) |> signed_in(user, secret)

      {:trusted, secret} ->
        signed_in(conn, user, secret)

      {:challenge, binding} when browser ->
        conn
        |> put_resp_cookie(@challenge_cookie, binding, cookie_opts(max_age: 600))
        |> put_status(:accepted)
        |> json(%{verification: "code"})

      {:challenge, binding} ->
        conn |> put_status(:accepted) |> json(%{verification: "code", challenge: binding})

      :not_required ->
        signed_in(conn, user)

      {:error, :mail_failed} ->
        error(conn, :service_unavailable, "could not send the sign-in code — try again in a moment")
    end
  end

  defp put_device_cookie(conn, secret),
    do: put_resp_cookie(conn, @device_cookie, secret, cookie_opts(max_age: 30 * 86_400))

  # HttpOnly + SameSite=Lax like the session cookie; Secure whenever the session one is.
  defp cookie_opts(extra \\ []) do
    [
      http_only: true,
      same_site: "Lax",
      secure: Application.get_env(:dissonance, :secure_session_cookie, false),
      path: "/auth"
    ] ++ extra
  end

  # One request per address per minute, for every address alike: the refusal carries the
  # wait (`retryAfter`, seconds) so the form can count it down, and says nothing about
  # whether the address has an account.
  def forgot(conn, %{"email" => identifier}) when is_binary(identifier) do
    with :ok <- AuthRateLimit.check_recovery_gap(identifier),
         :ok <- AuthRateLimit.check_recovery(identifier) do
      PasswordRecovery.request(identifier, lang: lang(conn))
      json(conn, %{status: "ok", retryAfter: AuthRateLimit.recovery_gap_seconds()})
    else
      {:wait, seconds} ->
        conn
        |> put_resp_header("retry-after", Integer.to_string(seconds))
        |> put_status(:too_many_requests)
        |> json(%{error: "wait a moment before asking for another link", retryAfter: seconds})

      :blocked ->
        # Same body as success: an address over the hourly cap looks like any other.
        json(conn, %{status: "ok", retryAfter: AuthRateLimit.recovery_gap_seconds()})
    end
  end

  def forgot(conn, _), do: error(conn, :bad_request, "email is required")

  def check_token(conn, %{"token" => token}) when is_binary(token) do
    case PasswordRecovery.check(token) do
      {:ok, purpose} -> json(conn, %{valid: true, purpose: purpose})
      {:error, _} -> error(conn, :gone, "this link is invalid or has expired")
    end
  end

  def check_token(conn, _), do: error(conn, :gone, "this link is invalid or has expired")

  def reset(conn, %{"token" => token, "password" => password} = params)
      when is_binary(token) and is_binary(password) do
    attrs = %{password: password, password_confirmation: params["password_confirmation"]}

    case PasswordRecovery.consume(token, attrs) do
      {:ok, user} ->
        # No session here: the person signs in with the new password (the link may have
        # been opened in a different browser than the app).
        json(conn, %{status: "ok", userId: user.id})

      {:error, :invalid} ->
        error(conn, :gone, "this link is invalid or has expired")

      {:error, %Ecto.Changeset{} = cs} ->
        conn
        |> put_status(:unprocessable_entity)
        |> json(%{error: "check the highlighted fields", fields: errors(cs)})
    end
  end

  def reset(conn, _), do: error(conn, :gone, "this link is invalid or has expired")

  def register(conn, %{"username" => _, "password" => _} = params) do
    attrs =
      Map.take(params, [
        "username",
        "password",
        "password_confirmation",
        "email",
        "display_name",
        "invite_code"
      ])

    case Accounts.register_with_password(attrs) do
      {:ok, user} ->
        registered(conn, user, params)

      {:ok, user, server} ->
        ServerController.post_welcome_message(server, user)
        registered(conn, user, params, %{serverId: server.id})

      # The server's plan has no room for one more member.
      {:error, {:plan_limit, key, max}} ->
        PlanLimit.refuse(conn, key, max)

      {:error, :registration_closed} ->
        error(conn, :forbidden, "this server isn't accepting new accounts")

      # The first account on an empty database (see Accounts.setup_code/0).
      {:error, :setup_code_required} ->
        error(conn, :forbidden, "the first account needs the setup code from the server log")

      {:error, :invalid_setup_code} ->
        error(conn, :forbidden, "that setup code isn't right")

      {:error, :invite_required} ->
        error(conn, :forbidden, "an invite code is required to join this server")

      {:error, :invalid_invite} ->
        error(conn, :forbidden, "that invite code doesn't exist")

      {:error, :invite_used_up} ->
        error(conn, :forbidden, "that invite code has expired or was already used")

      {:error, %Ecto.Changeset{} = cs} ->
        conn
        |> put_status(:unprocessable_entity)
        |> json(%{error: "check the highlighted fields", fields: errors(cs)})
    end
  end

  def register(conn, _), do: error(conn, :bad_request, "username and password are required")

  defp registered(conn, user, params, extra \\ %{}) do
    cond do
      # The device that just created the account is the first one it trusts.
      browser?(conn) and DeviceChallenge.enabled?() ->
        agent = get_req_header(conn, "user-agent") |> List.first()
        secret = DeviceChallenge.trust!(user, user_agent: agent)
        conn |> put_device_cookie(secret) |> put_status(:created) |> signed_in(user, secret, extra)

      # A native app that sent `device` proves the address first: the e-mailed code
      # comes now, and typing it opens the session and trusts the device.
      not browser?(conn) and is_binary(params["device"]) ->
        email_challenge(conn, user, params["device"])

      true ->
        conn |> put_status(:created) |> signed_in(user, nil, extra)
    end
  end

  # `device_secret`: the trusted device this sign-in came from, when there is one. The session
  # records which device it is (so ending the session from elsewhere forgets the device), and
  # a native app gets the secret to keep; a browser already has it in its cookie.
  defp signed_in(conn, user, device_secret \\ nil, extra \\ %{}) do
    case Accounts.create_session(user,
           user_agent: get_req_header(conn, "user-agent") |> List.first(),
           ip_address: DissonanceWeb.ClientIP.get(conn),
           device: DeviceChallenge.device_ref(device_secret)
         ) do
      {:ok, {raw_token, _}} ->
        body =
          cond do
            browser?(conn) -> %{userId: user.id}
            device_secret -> %{token: raw_token, userId: user.id, deviceSecret: device_secret}
            true -> %{token: raw_token, userId: user.id}
          end

        conn
        |> put_session(:token, raw_token)
        |> configure_session(renew: true)
        |> json(Map.merge(extra, body))

      # Suspended while typing the e-mailed code.
      {:error, :suspended} ->
        error(conn, :forbidden, "account suspended")
    end
  end

  # Browsers send `Origin` on every POST and a page can't remove it; the native apps
  # (reqwest) never send it.
  defp browser?(conn), do: get_req_header(conn, "origin") != []

  # "pt-BR,pt;q=0.9,en;q=0.8" -> "pt-BR": the e-mail follows the browser's first language.
  defp lang(conn) do
    case get_req_header(conn, "accept-language") do
      [value | _] -> value |> String.split(",") |> List.first() |> String.split(";") |> List.first() |> String.trim()
      _ -> nil
    end
  end

  defp error(conn, status, msg), do: conn |> put_status(status) |> json(%{error: msg})

  defp errors(cs) do
    Ecto.Changeset.traverse_errors(cs, fn {msg, opts} ->
      Enum.reduce(opts, msg, fn {k, v}, acc -> String.replace(acc, "%{#{k}}", to_string(v)) end)
    end)
  end
end
