defmodule DissonanceWeb.TwoFactorTest do
  # Not async: the rate-limit storage is global.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{Totp, TwoFactor, User}
  alias Dissonance.Repo

  import Ecto.Query, only: [from: 2]

  @password "correct horse battery"
  @origin "http://localhost:5173"

  defp user! do
    n = System.unique_integer([:positive])

    Repo.insert!(%User{
      username: "tf#{n}",
      email: "tf#{n}@example.com",
      display_name: "Ana",
      password_hash: Argon2.hash_pwd_salt(@password)
    })
  end

  defp signed_in(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> init_test_session(%{token: token})
  end

  defp browser(conn \\ build_conn()), do: put_req_header(conn, "origin", @origin)

  defp login(conn, user),
    do: post(conn, "/auth/password/login", %{username: user.username, password: @password})

  # A native app on a device the account already trusts (`device` = its saved secret).
  defp login(conn, user, device),
    do: post(conn, "/auth/password/login", %{username: user.username, password: @password, device: device})

  defp keep(conn, from) do
    # Deleted cookies (no value) are dropped, like a browser does.
    Enum.reduce(from.resp_cookies, conn, fn {name, cookie}, acc ->
      if cookie[:value] in [nil, ""], do: acc, else: put_req_cookie(acc, name, cookie.value)
    end)
  end

  # Turns two-factor on through the endpoints; returns {raw secret, backup codes}.
  defp enable!(user) do
    %{"secret" => b32, "qr" => qr, "uri" => uri} =
      signed_in(user) |> post("/api/me/2fa/setup", %{password: @password}) |> json_response(200)

    assert qr =~ "data:image/png;base64,"
    assert uri =~ "otpauth://totp/Dissonance%3A#{user.username}?"
    secret = Base.decode32!(b32, padding: false)

    %{"backupCodes" => codes} =
      signed_in(user)
      |> post("/api/me/2fa/enable", %{code: Totp.code(secret, Totp.step())})
      |> json_response(200)

    {secret, codes}
  end

  # The app's code for the next step: the current one was spent turning it on.
  defp next_code(secret), do: Totp.code(secret, Totp.step() + 1)

  describe "Totp (RFC 6238, SHA-1 vectors, last six digits)" do
    test "codes match the RFC" do
      secret = "12345678901234567890"

      for {time, code} <- [
            {59, "287082"},
            {1_111_111_109, "081804"},
            {1_234_567_890, "005924"},
            {2_000_000_000, "279037"}
          ] do
        assert Totp.code(secret, Totp.step(time)) == code
        assert {:ok, _} = Totp.verify(secret, code, time)
      end
    end

    test "one step of drift either way, never more; spaces don't matter" do
      secret = Totp.new_secret()
      now = 1_700_000_000
      s = Totp.step(now)
      assert {:ok, ^s} = Totp.verify(secret, Totp.code(secret, s), now)
      assert {:ok, _} = Totp.verify(secret, Totp.code(secret, s - 1), now)
      assert {:ok, _} = Totp.verify(secret, Totp.code(secret, s + 1), now)
      assert :error = Totp.verify(secret, Totp.code(secret, s + 2), now)
      <<a::binary-3, b::binary-3>> = Totp.code(secret, s)
      assert {:ok, _} = Totp.verify(secret, a <> " " <> b, now)
      assert :error = Totp.verify(secret, "abc123", now)
    end

    test "the stored secret is encrypted and reads back" do
      secret = Totp.new_secret()
      stored = Totp.encrypt(secret)
      refute stored =~ secret
      assert Totp.decrypt(stored) == secret
      assert Totp.decrypt("not ours") == nil
    end
  end

  describe "settings" do
    test "setup asks for the password; enable takes a first code and gives 10 backup codes" do
      u = user!()
      assert signed_in(u) |> post("/api/me/2fa/setup", %{password: "nope"}) |> json_response(401)
      assert %{"enabled" => false} = signed_in(u) |> get("/api/me/2fa") |> json_response(200)

      %{"secret" => b32} =
        signed_in(u) |> post("/api/me/2fa/setup", %{password: @password}) |> json_response(200)

      secret = Base.decode32!(b32, padding: false)
      assert signed_in(u) |> post("/api/me/2fa/enable", %{code: "000000"}) |> json_response(422)

      %{"backupCodes" => codes} =
        signed_in(u)
        |> post("/api/me/2fa/enable", %{code: Totp.code(secret, Totp.step())})
        |> json_response(200)

      assert length(codes) == 10
      assert Enum.all?(codes, &(&1 =~ ~r/^[a-z2-9]{4}-[a-z2-9]{4}$/))

      assert %{"enabled" => true, "backupCodesLeft" => 10} =
               signed_in(u) |> get("/api/me/2fa") |> json_response(200)

      assert %{"data" => %{"twoFactorEnabled" => true}} =
               signed_in(u) |> get("/api/me") |> json_response(200)

      # Encrypted at rest; a second setup is refused while it's on.
      row = Repo.get!(User, u.id)
      refute row.totp_secret =~ secret

      assert signed_in(u)
             |> post("/api/me/2fa/setup", %{password: @password})
             |> json_response(409)
    end

    test "turning it off and new backup codes need a current code" do
      u = user!()
      {secret, [first | _]} = enable!(u)

      %{"backupCodes" => fresh} =
        signed_in(u)
        |> post("/api/me/2fa/backup-codes", %{code: next_code(secret)})
        |> json_response(200)

      # The old codes stopped working; a new one turns it off.
      assert signed_in(u) |> post("/api/me/2fa/disable", %{code: first}) |> json_response(422)

      assert %{"status" => "ok"} =
               signed_in(u)
               |> post("/api/me/2fa/disable", %{code: hd(fresh)})
               |> json_response(200)

      assert %{"enabled" => false} = signed_in(u) |> get("/api/me/2fa") |> json_response(200)
      refute TwoFactor.enabled?(Repo.get!(User, u.id))
    end
  end

  describe "signing in with two-factor on" do
    test "a browser is asked for the app's code, which works once; then it's trusted" do
      u = user!()
      {secret, _} = enable!(u)

      conn = browser() |> login(u)
      assert %{"verification" => "totp"} = body = json_response(conn, 202)
      refute Map.has_key?(body, "challenge")
      refute Map.has_key?(body, "token")
      pending = keep(browser(), conn)

      # The code that turned it on was spent: the same step is refused.
      assert pending
             |> post("/auth/password/login/verify", %{code: Totp.code(secret, Totp.step())})
             |> json_response(401)

      done = pending |> post("/auth/password/login/verify", %{code: next_code(secret)})
      assert %{"userId" => id} = json_response(done, 200)
      assert id == u.id

      # The same browser comes back: no code this time.
      again = keep(browser(), done) |> login(u)
      assert %{"userId" => ^id} = json_response(again, 200)
    end

    test "the native apps get the step in the answer, and a backup code works once" do
      u = user!()
      {_secret, [backup | _]} = enable!(u)

      assert %{"verification" => "totp", "challenge" => challenge} =
               build_conn() |> login(u) |> json_response(202)

      body =
        build_conn()
        |> post("/auth/password/login/verify", %{
          challenge: challenge,
          code: String.upcase(backup)
        })
        |> json_response(200)

      assert is_binary(body["token"])

      assert %{"enabled" => true, "backupCodesLeft" => 9} =
               signed_in(u) |> get("/api/me/2fa") |> json_response(200)

      # Spent: a new sign-in can't use it again.
      %{"challenge" => c2} = build_conn() |> login(u) |> json_response(202)

      assert build_conn()
             |> post("/auth/password/login/verify", %{challenge: c2, code: backup})
             |> json_response(401)
    end

    test "without the step, or after turning it off, nothing changes for the native apps" do
      u = user!()
      assert %{"token" => _} = build_conn() |> login(u, Accounts.DeviceChallenge.trust!(u)) |> json_response(200)

      {secret, _} = enable!(u)

      assert build_conn()
             |> post("/auth/password/login/verify", %{code: next_code(secret)})
             |> json_response(410)

      signed_in(u)
      |> post("/api/me/2fa/disable", %{code: next_code(secret)})
      |> json_response(200)

      assert %{"token" => _} = build_conn() |> login(u, Accounts.DeviceChallenge.trust!(u)) |> json_response(200)
    end
  end

  describe "an admin turns it off (lost phone and backup codes)" do
    setup do
      Application.put_env(:swoosh, :shared_test_process, self())
      on_exit(fn -> Application.delete_env(:swoosh, :shared_test_process) end)
      :ok
    end

    defp with_role(role) do
      u = user!()
      u |> Ecto.Changeset.change(role: role) |> Repo.update!() |> Dissonance.TeamFixtures.team_ready()
    end

    test "admins can, below their rung; it's logged and the person is e-mailed" do
      u = user!()
      enable!(u)
      admin = with_role("admin")
      staff = with_role("staff")

      # Staff can't (admins only); nobody on their own account.
      assert signed_in(staff) |> delete("/api/admin/users/#{u.id}/2fa") |> json_response(403)
      assert signed_in(admin) |> delete("/api/admin/users/#{admin.id}/2fa") |> json_response(403)

      assert %{"data" => %{"twoFactor" => false}} =
               signed_in(admin) |> delete("/api/admin/users/#{u.id}/2fa") |> json_response(200)

      refute TwoFactor.enabled?(Repo.get!(User, u.id))
      assert %{"token" => _} = build_conn() |> login(u, Accounts.DeviceChallenge.trust!(u)) |> json_response(200)

      assert_receive {:email, email}, 2_000
      assert email.to == [{"Ana", u.email}]
      assert email.subject =~ "dois fatores"
      refute email.text_body =~ "https://"

      assert [%{action: "user.2fa_reset"}] =
               Repo.all(from(l in Dissonance.Accounts.AdminLog, where: l.target_id == ^u.id))

      # Already off: nothing to do.
      assert signed_in(admin) |> delete("/api/admin/users/#{u.id}/2fa") |> json_response(409)
    end
  end

  describe "its own encryption key (DATA_ENCRYPTION_KEY)" do
    setup do
      before = Application.get_env(:dissonance, :data_encryption)
      on_exit(fn -> Application.put_env(:dissonance, :data_encryption, before || []) end)
      :ok
    end

    defp use_keys(key, old \\ []),
      do: Application.put_env(:dissonance, :data_encryption, key: key, old_keys: old)

    test "secrets from before the key still read, and move to it when used" do
      use_keys(nil)
      u = user!()
      {secret, _} = enable!(u)

      # The key is set later: the old secret is read with SECRET_KEY_BASE, not the current key.
      k1 = String.duplicate("a", 40)
      use_keys(k1)
      assert {^secret, false} = Totp.read(Repo.get!(User, u.id).totp_secret)

      # A sign-in uses it: written again with the current key.
      %{"challenge" => c} = build_conn() |> login(u) |> json_response(202)

      assert %{"token" => _} =
               build_conn()
               |> post("/auth/password/login/verify", %{challenge: c, code: next_code(secret)})
               |> json_response(200)

      assert {^secret, true} = Totp.read(Repo.get!(User, u.id).totp_secret)

      # Changing the key: the old one goes to the old list and keeps working.
      k2 = String.duplicate("b", 40)
      use_keys(k2, [k1])
      assert {^secret, false} = Totp.read(Repo.get!(User, u.id).totp_secret)

      # Without the old key, nothing reads it (which is why the list exists).
      use_keys(k2)
      assert Totp.read(Repo.get!(User, u.id).totp_secret) == nil
    end

    test "changing SECRET_KEY_BASE doesn't matter once the key is set" do
      use_keys(String.duplicate("c", 40))
      secret = Totp.new_secret()
      stored = Totp.encrypt(secret)

      endpoint = Application.get_env(:dissonance, DissonanceWeb.Endpoint)
      on_exit(fn -> Application.put_env(:dissonance, DissonanceWeb.Endpoint, endpoint) end)

      Application.put_env(
        :dissonance,
        DissonanceWeb.Endpoint,
        Keyword.put(endpoint, :secret_key_base, String.duplicate("z", 64))
      )

      assert Totp.decrypt(stored) == secret
    end
  end
end
