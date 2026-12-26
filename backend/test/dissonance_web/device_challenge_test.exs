defmodule DissonanceWeb.DeviceChallengeTest do
  # Not async: Swoosh's test adapter and the rate-limit storage are global.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{DeviceChallenge, LoginChallenge, TrustedDevice, User}
  alias Dissonance.Repo

  @password "correct horse battery"
  @origin "http://localhost:5173"
  @device "_dissonance_device"
  @pending "_dissonance_login"

  setup do
    Application.put_env(:swoosh, :shared_test_process, self())
    on_exit(fn -> Application.delete_env(:swoosh, :shared_test_process) end)
    :ok
  end

  defp user!(attrs \\ %{}) do
    n = System.unique_integer([:positive])

    Repo.insert!(
      struct!(
        %User{
          username: "dc#{n}",
          email: "dc#{n}@example.com",
          display_name: "Ana",
          password_hash: Argon2.hash_pwd_salt(@password)
        },
        attrs
      )
    )
  end

  defp browser(conn \\ build_conn()), do: put_req_header(conn, "origin", @origin)

  defp login(conn, user, password \\ @password),
    do: post(conn, "/auth/password/login", %{username: user.username, password: password})

  defp verify(conn, code), do: post(conn, "/auth/password/login/verify", %{code: code})

  # The browser keeps the cookies it was given and sends them back.
  defp keep(conn, from) do
    Enum.reduce(from.resp_cookies, conn, fn {name, %{value: value}}, acc ->
      if value in [nil, ""], do: acc, else: put_req_cookie(acc, name, value)
    end)
  end

  defp cookie(conn, name), do: conn.resp_cookies[name]

  defp mailed_code do
    assert_receive {:email, email}, 2_000
    [_, code] = Regex.run(~r/\b(\d{6})\b/, email.text_body)
    {code, email}
  end

  defp wrong_code(code), do: if(code == "000000", do: "111111", else: "000000")

  # Signs in on a fresh browser and returns {pending-step conn, the mailed code}.
  defp ask_for_code(user) do
    conn = browser() |> login(user)
    assert %{"verification" => "code"} = json_response(conn, 202)
    {code, _} = mailed_code()
    {keep(browser(), conn), conn, code}
  end

  describe "a new browser" do
    test "gets a code by e-mail and no session yet" do
      u = user!()
      conn = browser() |> login(u)

      assert %{"verification" => "code"} = body = json_response(conn, 202)
      refute Map.has_key?(body, "token")
      refute Map.has_key?(body, "userId")

      {code, email} = mailed_code()
      assert code =~ ~r/^\d{6}$/
      assert email.to == [{"Ana", u.email}]
      assert email.subject =~ "código"
      refute email.text_body =~ "http"

      assert %{http_only: true, path: "/auth"} = cookie(conn, @pending)
      assert cookie(conn, "_dissonance_session") == nil or get_session(conn, :token) == nil

      # Nothing is stored in clear text.
      row = Repo.one(from(c in LoginChallenge, where: c.user_id == ^u.id))
      refute row.code_hash =~ code
      assert row.attempts == 0
    end

    test "the right code signs in, trusts the device and verifies the address" do
      u = user!()
      {pending, _, code} = ask_for_code(u)

      conn = verify(pending, code)
      assert %{"userId" => id} = body = json_response(conn, 200)
      assert id == u.id
      refute Map.has_key?(body, "token")

      assert %{http_only: true, path: "/auth", max_age: max_age} = cookie(conn, @device)
      assert max_age == 30 * 86_400
      assert cookie(conn, @pending).max_age == 0
      assert Repo.get!(User, u.id).email_verified_at
      assert Repo.aggregate(from(d in TrustedDevice, where: d.user_id == ^u.id), :count) == 1

      # The cookie session works for the API.
      assert conn |> recycle() |> get(~p"/api/me") |> json_response(200)
    end

    test "the code works only once" do
      u = user!()
      {pending, _, code} = ask_for_code(u)

      assert verify(pending, code) |> json_response(200)
      assert verify(pending, code) |> json_response(410)
    end

    test "spaces and a dash in the typed code are fine" do
      u = user!()
      {pending, _, code} = ask_for_code(u)
      <<a::binary-size(3), b::binary-size(3)>> = code

      assert verify(pending, " #{a}-#{b} ") |> json_response(200)
    end

    test "a trusted device signs in with no code, and keeps the same cookie" do
      u = user!()
      {pending, _, code} = ask_for_code(u)
      done = verify(pending, code)
      secret = cookie(done, @device).value

      second = browser() |> put_req_cookie(@device, secret) |> login(u)
      assert %{"userId" => _} = json_response(second, 200)
      assert cookie(second, @device).value == secret
      refute_received {:email, _}
    end

    test "another account does not inherit the device" do
      a = user!()
      b = user!()
      {pending, _, code} = ask_for_code(a)
      secret = pending |> verify(code) |> cookie(@device) |> Map.fetch!(:value)

      conn = browser() |> put_req_cookie(@device, secret) |> login(b)
      assert %{"verification" => "code"} = json_response(conn, 202)
    end

    test "an expired trust asks for a code again" do
      u = user!()
      secret = DeviceChallenge.trust!(u)
      past = DateTime.add(DateTime.utc_now(), -60, :second)
      Repo.update_all(from(d in TrustedDevice, where: d.user_id == ^u.id), set: [expires_at: past])

      conn = browser() |> put_req_cookie(@device, secret) |> login(u)
      assert %{"verification" => "code"} = json_response(conn, 202)
    end
  end

  describe "the code" do
    test "a wrong code costs an attempt and the right one still works after" do
      u = user!()
      {pending, _, code} = ask_for_code(u)

      assert verify(pending, wrong_code(code)) |> json_response(401)
      assert Repo.one(from(c in LoginChallenge, where: c.user_id == ^u.id)).attempts == 1
      assert verify(pending, code) |> json_response(200)
    end

    test "five wrong codes kill the step, even for the right code" do
      u = user!()
      {pending, _, code} = ask_for_code(u)
      bad = wrong_code(code)

      for _ <- 1..4, do: assert(verify(pending, bad) |> json_response(401))
      # The fifth miss is the one that closes it.
      assert verify(pending, bad) |> json_response(410)
      assert verify(pending, code) |> json_response(410)
    end

    test "an expired code is refused" do
      u = user!()
      {pending, _, code} = ask_for_code(u)
      past = DateTime.add(DateTime.utc_now(), -1, :second)
      Repo.update_all(from(c in LoginChallenge, where: c.user_id == ^u.id), set: [expires_at: past])

      assert %{"error" => msg} = verify(pending, code) |> json_response(410)
      assert msg =~ "expired"
    end

    test "asking for a new code retires the previous one" do
      u = user!()
      {first, _, old_code} = ask_for_code(u)
      {second, _, new_code} = ask_for_code(u)

      assert verify(first, old_code) |> json_response(410)
      assert verify(second, new_code) |> json_response(200)
    end

    test "the code without the browser's pending cookie is useless" do
      u = user!()
      {_pending, _, code} = ask_for_code(u)

      assert verify(browser(), code) |> json_response(410)
    end

    test "a code typed in another browser is useless" do
      a = user!()
      b = user!()
      {_, _, code_a} = ask_for_code(a)
      {pending_b, _, _} = ask_for_code(b)

      # b's pending step with a's code
      assert verify(pending_b, code_a) |> json_response(401)
    end

    test "a missing or non-text code is refused" do
      u = user!()
      {pending, _, _} = ask_for_code(u)

      assert post(pending, "/auth/password/login/verify", %{}) |> json_response(401)
      assert post(pending, "/auth/password/login/verify", %{code: 123_456}) |> json_response(401)
    end
  end

  describe "a native app that asks for the code (sends `device`)" do
    defp native_login(user, device, password \\ @password),
      do: post(build_conn(), "/auth/password/login", %{username: user.username, password: password, device: device})

    defp native_verify(challenge, code),
      do: post(build_conn(), "/auth/password/login/verify", %{challenge: challenge, code: code, trust_device: true})

    test "a new device gets a code and the challenge, and no token yet" do
      u = user!()
      conn = native_login(u, "")

      assert %{"verification" => "code", "challenge" => challenge} = body = json_response(conn, 202)
      assert is_binary(challenge)
      refute Map.has_key?(body, "token")

      {code, _} = mailed_code()
      assert code =~ ~r/^\d{6}$/
    end

    test "the right code gives the token and a device secret that skips the next code" do
      u = user!()
      %{"challenge" => challenge} = native_login(u, "") |> json_response(202)
      {code, _} = mailed_code()

      assert %{"token" => token, "deviceSecret" => secret} = native_verify(challenge, code) |> json_response(200)
      assert is_binary(token) and is_binary(secret)
      assert Repo.get!(User, u.id).email_verified_at

      assert %{"token" => _} = native_login(u, secret) |> json_response(200)
      refute_received {:email, _}
    end

    test "a wrong code is refused and the step stays" do
      u = user!()
      %{"challenge" => challenge} = native_login(u, "") |> json_response(202)
      {code, _} = mailed_code()

      assert native_verify(challenge, wrong_code(code)) |> json_response(401)
      assert native_verify(challenge, code) |> json_response(200)
    end

    test "another account does not inherit the device secret" do
      a = user!()
      b = user!()
      %{"challenge" => c} = native_login(a, "") |> json_response(202)
      {code, _} = mailed_code()
      %{"deviceSecret" => secret} = native_verify(c, code) |> json_response(200)

      assert %{"verification" => "code"} = native_login(b, secret) |> json_response(202)
    end

    test "registering mails a code first and only the code opens the session" do
      email = "native#{System.unique_integer([:positive])}@example.com"

      conn =
        post(build_conn(), "/auth/password/register", %{
          username: "native#{System.unique_integer([:positive])}",
          password: @password,
          email: email,
          invite_code: invite_code(),
          device: ""
        })

      assert %{"verification" => "code", "challenge" => challenge} = body = json_response(conn, 202)
      refute Map.has_key?(body, "token")

      {code, mail} = mailed_code()
      assert mail.to |> hd() |> elem(1) == email

      assert %{"token" => _, "deviceSecret" => _} = native_verify(challenge, code) |> json_response(200)
      assert Repo.get_by!(User, email: email).email_verified_at
    end
  end

  describe "a client with no Origin and no `device` (curl, native apps up to 0.9.0)" do
    test "gets the code step, not a token: the password alone is not enough" do
      u = user!()
      conn = build_conn() |> login(u)

      assert %{"verification" => "code", "challenge" => challenge} = json_response(conn, 202)
      refute Map.has_key?(json_response(conn, 202), "token")
      {code, _} = mailed_code()

      assert %{"token" => _} =
               post(build_conn(), "/auth/password/login/verify", %{challenge: challenge, code: code})
               |> json_response(200)
    end
  end

  describe "who is not asked" do

    test "an account with no e-mail address" do
      u = user!(%{email: nil})
      conn = browser() |> login(u)

      assert %{"userId" => _} = json_response(conn, 200)
      refute_received {:email, _}
    end

    test "a wrong password gets no code" do
      u = user!()
      conn = browser() |> login(u, "not the password")

      assert json_response(conn, 401)
      refute_received {:email, _}
    end

    test "a server with no e-mail configured does not lock anyone out" do
      u = user!()
      previous = Application.get_env(:dissonance, Dissonance.Mailer)
      Application.put_env(:dissonance, Dissonance.Mailer, adapter: Dissonance.Mailer.NoDelivery)
      on_exit(fn -> Application.put_env(:dissonance, Dissonance.Mailer, previous) end)

      refute DeviceChallenge.enabled?()
      assert %{"userId" => _} = browser() |> login(u) |> json_response(200)
    end
  end

  defmodule FailingAdapter do
    use Swoosh.Adapter
    def deliver(_email, _config), do: {:error, {500, %{"name" => "application_error", "message" => "boom"}}}
  end

  test "when the e-mail cannot be sent nobody is signed in and no step is left over" do
    u = user!()
    previous = Application.get_env(:dissonance, Dissonance.Mailer)
    Application.put_env(:dissonance, Dissonance.Mailer, adapter: FailingAdapter)
    on_exit(fn -> Application.put_env(:dissonance, Dissonance.Mailer, previous) end)

    conn = browser() |> login(u)

    assert %{"error" => msg} = json_response(conn, 503)
    assert msg =~ "could not send"
    assert cookie(conn, @pending) == nil
    assert Repo.aggregate(LoginChallenge, :count) == 0
  end

  describe "registration and password reset" do
    test "the browser that creates the account is trusted from the start" do
      conn =
        browser()
        |> post("/auth/password/register", %{
          username: "newbie#{System.unique_integer([:positive])}",
          password: @password,
          email: "newbie#{System.unique_integer([:positive])}@example.com",
          invite_code: invite_code()
        })

      assert %{"userId" => id} = json_response(conn, 201)
      assert %{value: secret} = cookie(conn, @device)

      # Signing in again from that browser needs no code.
      user = Repo.get!(User, id)
      again = browser() |> put_req_cookie(@device, secret) |> login(user)
      assert %{"userId" => ^id} = json_response(again, 200)
    end

    test "resetting the password forgets every trusted device" do
      u = user!()
      secret = DeviceChallenge.trust!(u)
      {_, _, _} = ask_for_code(u)

      DeviceChallenge.forget_all(u)

      assert Repo.aggregate(from(d in TrustedDevice, where: d.user_id == ^u.id), :count) == 0
      assert Repo.aggregate(from(c in LoginChallenge, where: c.user_id == ^u.id), :count) == 0

      conn = browser() |> put_req_cookie(@device, secret) |> login(u)
      assert %{"verification" => "code"} = json_response(conn, 202)
    end

    defp invite_code do
      admin = user!()
      {:ok, invite} = Accounts.create_account_invite(admin, %{"max_uses" => 5})
      invite.code
    end
  end

  # A trusted device plus the password signs in with no code. So whatever ends a device's
  # access from elsewhere must end that trust too, or the device just signs in again.
  describe "a trusted device stops being one" do
    # A browser that typed the e-mailed code: {its device secret, its signed-in conn}.
    defp trusted_browser(user) do
      {pending, _, code} = ask_for_code(user)
      done = verify(pending, code)
      assert json_response(done, 200)
      {cookie(done, @device).value, done}
    end

    defp login_from(user, secret), do: browser() |> put_req_cookie(@device, secret) |> login(user)

    defp asked_for_code?(conn), do: match?(%{"verification" => _}, json_response(conn, 202))

    defp other_session_id(user, done) do
      [%{session: s}] =
        user |> Accounts.list_sessions(get_session(done, :token)) |> Enum.reject(& &1.current)

      s.id
    end

    test "when its session is signed out from another device" do
      u = user!()
      {theirs, _} = trusted_browser(u)
      {mine, me} = trusted_browser(u)

      id = other_session_id(u, me)
      assert me |> recycle() |> delete("/api/me/sessions/#{id}") |> response(204)

      assert login_from(u, theirs) |> asked_for_code?()
      # The device that did it is still the account's.
      assert %{"userId" => _} = login_from(u, mine) |> json_response(200)
    end

    test "when every other session is signed out; this device stays" do
      u = user!()
      {theirs, _} = trusted_browser(u)
      {mine, me} = trusted_browser(u)

      assert %{"count" => 1} = me |> recycle() |> delete("/api/me/sessions") |> json_response(200)

      assert login_from(u, theirs) |> asked_for_code?()
      assert %{"userId" => _} = login_from(u, mine) |> json_response(200)
    end

    test "a device with no session left is forgotten by 'sign out everywhere else' too" do
      u = user!()
      {theirs, them} = trusted_browser(u)
      # They logged out, which keeps the device trusted: it is waiting to be used again.
      assert them |> recycle() |> delete("/auth/logout") |> response(:no_content)
      {_mine, me} = trusted_browser(u)

      me |> recycle() |> delete("/api/me/sessions") |> json_response(200)
      assert login_from(u, theirs) |> asked_for_code?()
    end

    test "when an admin revokes the account's access" do
      u = user!()
      {secret, _} = trusted_browser(u)

      Accounts.revoke_access(u)

      assert Repo.aggregate(from(d in TrustedDevice, where: d.user_id == ^u.id), :count) == 0
      assert login_from(u, secret) |> asked_for_code?()
    end

    test "when the account is suspended, also after the suspension is lifted" do
      now = DateTime.truncate(DateTime.utc_now(), :second)
      admin = user!(%{role: "owner", totp_enabled_at: now, totp_secret: <<1>>})
      u = user!()
      {secret, _} = trusted_browser(u)

      assert {:ok, suspended} = Accounts.suspend(admin, u)
      assert {:ok, back} = Accounts.unsuspend(admin, suspended)

      assert login_from(back, secret) |> asked_for_code?()
    end

    test "when two-factor is turned on: the app's code is asked, except where it was turned on" do
      u = user!()
      {theirs, _} = trusted_browser(u)
      {mine, me} = trusted_browser(u)

      {:ok, %{secret: b32}} = Accounts.TwoFactor.begin_setup(u)
      totp = Base.decode32!(b32, padding: false)
      code = Accounts.Totp.code(totp, Accounts.Totp.step())
      assert {:ok, _backup} = Accounts.TwoFactor.enable(u, code, get_session(me, :token))

      # Trusted by an e-mailed code before: it does not skip the new step.
      assert %{"verification" => "totp"} = login_from(u, theirs) |> json_response(202)
      assert %{"userId" => _} = login_from(u, mine) |> json_response(200)
    end

    test "two-factor turned on with no session at hand forgets every device" do
      u = user!()
      {secret, _} = trusted_browser(u)

      {:ok, %{secret: b32}} = Accounts.TwoFactor.begin_setup(u)
      totp = Base.decode32!(b32, padding: false)
      assert {:ok, _} = Accounts.TwoFactor.enable(u, Accounts.Totp.code(totp, Accounts.Totp.step()))

      assert %{"verification" => "totp"} = login_from(u, secret) |> json_response(202)
    end

    test "not by logging out: the person's own browser is still theirs" do
      u = user!()
      {secret, done} = trusted_browser(u)

      assert done |> recycle() |> delete("/auth/logout") |> response(:no_content)
      assert %{"userId" => _} = login_from(u, secret) |> json_response(200)
    end

    test "not by signing out an older session of the same browser" do
      u = user!()
      {secret, _first} = trusted_browser(u)
      second = login_from(u, secret)
      assert json_response(second, 200)

      id = other_session_id(u, second)
      assert second |> recycle() |> delete("/api/me/sessions/#{id}") |> response(204)

      assert %{"userId" => _} = login_from(u, secret) |> json_response(200)
    end

    test "a native app's device too" do
      u = user!()
      %{"challenge" => challenge} = native_login(u, "") |> json_response(202)
      {code, _} = mailed_code()
      %{"deviceSecret" => device} = native_verify(challenge, code) |> json_response(200)
      {_mine, me} = trusted_browser(u)

      id = other_session_id(u, me)
      assert me |> recycle() |> delete("/api/me/sessions/#{id}") |> response(204)

      assert %{"verification" => "code"} = native_login(u, device) |> json_response(202)
    end
  end

  describe "rate limit" do
    test "the code attempts per browser are capped" do
      previous = Application.get_env(:dissonance, DissonanceWeb.AuthRateLimit)

      Application.put_env(
        :dissonance,
        DissonanceWeb.AuthRateLimit,
        Keyword.put(previous, :code_per_10_minutes, 3)
      )

      on_exit(fn -> Application.put_env(:dissonance, DissonanceWeb.AuthRateLimit, previous) end)

      ip = {10, 9, 8, System.unique_integer([:positive]) |> rem(250)}
      pending = browser() |> Map.put(:remote_ip, ip)

      statuses = for _ <- 1..6, do: pending |> verify("000000") |> Map.fetch!(:status)
      assert 429 in statuses
    end
  end
end
