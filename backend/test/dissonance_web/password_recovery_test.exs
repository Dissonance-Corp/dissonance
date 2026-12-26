defmodule DissonanceWeb.PasswordRecoveryTest do
  # Not async: Swoosh's test adapter and the shared TaskSupervisor are global.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.{Accounts, Repo}
  alias Dissonance.Accounts.{PasswordRecovery, PasswordToken, User}

  setup do
    System.delete_env("REGISTRATION")
    on_exit(fn -> System.delete_env("REGISTRATION") end)

    # Mail is sent from a supervised task: make the test adapter report to this process.
    Application.put_env(:swoosh, :shared_test_process, self())
    on_exit(fn -> Application.delete_env(:swoosh, :shared_test_process) end)
    :ok
  end

  defp uniq(prefix), do: "#{prefix}#{System.unique_integer([:positive])}"

  # An old account: from Google, verified address, no username, no password.
  defp google_user!(attrs \\ %{}) do
    profile =
      Map.merge(
        %{
          google_sub: uniq("sub"),
          email: "#{uniq("old")}@gmail.com",
          display_name: "Old Timer",
          avatar_url: "https://example.com/a.png"
        },
        attrs
      )

    # New Google accounts need an allowlisted email unless registration is open.
    Accounts.allow_email(profile.email)
    {:ok, user} = Accounts.find_or_create_user(profile)

    # Production rows were backfilled by the migration; mirror that here.
    user |> Ecto.Changeset.change(email_verified_at: ~U[2024-01-01 00:00:00Z]) |> Repo.update!()
  end

  defp password_user! do
    email = "#{uniq("pw")}@example.com"

    {:ok, user} =
      Accounts.register_with_password(%{
        "username" => uniq("pw"),
        "password" => "correct horse battery",
        "email" => email,
        "invite_code" => invite_code()
      })

    {user, email}
  end

  defp invite_code do
    admin = google_user!()
    {:ok, invite} = Accounts.create_account_invite(admin, %{"max_uses" => 5})
    invite.code
  end

  defp forgot(email), do: post(build_conn(), "/auth/password/forgot", %{email: email})

  # The route's own one-minute gap (tested on its own below), cleared so a test can ask
  # again at once.
  defp skip_gap(email) do
    key = {:recovery_gap, email |> String.trim() |> String.downcase()}
    past = System.system_time(:millisecond) - 1
    {mod, name} = Dissonance.RateLimit.storage()
    :ok = mod.write(name, key, past, past)
  end

  # Request a link and return the raw token out of the e-mail that was "sent".
  defp token_from_mail do
    assert_receive {:email, email}, 2_000
    [_, token] = Regex.run(~r{reset-password#token=([A-Za-z0-9_-]+)}, email.text_body)
    {email, token}
  end

  defp reset(token, password \\ "a brand new passphrase", confirmation \\ nil) do
    post(build_conn(), "/auth/password/reset", %{
      token: token,
      password: password,
      password_confirmation: confirmation || password
    })
  end

  describe "request" do
    test "a Google account gets a branded e-mail with a setup link" do
      user = google_user!()
      assert %{"status" => "ok"} = json_response(forgot(user.email), 200)

      {email, token} = token_from_mail()
      assert email.to == [{"Old Timer", user.email}]
      assert email.subject == "Configure sua senha no Dissonance"
      assert email.html_body =~ "Configurar minha senha"
      assert email.html_body =~ "#7667F5"
      assert email.html_body =~ "60 minutos"
      assert email.html_body =~ "ignore este e-mail"
      assert email.text_body =~ "https://dissonance.test/app/reset-password#token="
      assert email.html_body =~ "https://dissonance.test/app/reset-password#token=#{token}"
      # The token is in the URL fragment: never sent to any server, so it stays out of logs.
      refute email.text_body =~ "?token="
    end

    test "the e-mail follows the browser language" do
      user = google_user!()

      build_conn()
      |> put_req_header("accept-language", "en-US,en;q=0.9")
      |> post("/auth/password/forgot", %{email: user.email})

      assert_receive {:email, email}, 2_000
      assert email.subject == "Set up your Dissonance password"
    end

    test "an unknown address gets the same answer and no e-mail" do
      known = json_response(forgot(google_user!().email), 200)
      unknown = json_response(forgot("nobody@example.com"), 200)
      assert known == unknown
      assert_receive {:email, _}, 2_000
      refute_receive {:email, _}, 300
    end

    test "an unverified address is never mailed a setup link" do
      user = google_user!()
      user |> Ecto.Changeset.change(email_verified_at: nil) |> Repo.update!()
      assert %{"status" => "ok"} = json_response(forgot(user.email), 200)
      refute_receive {:email, _}, 300
    end

    test "a password account gets a reset link" do
      {_user, email} = password_user!()
      forgot(email)
      {mail, _token} = token_from_mail()
      assert mail.subject == "Redefini\u00e7\u00e3o de senha \u2014 Dissonance"
    end

    test "asking again within a minute does not mail again (the account holds the line too)" do
      user = google_user!()
      PasswordRecovery.request(user.email)
      PasswordRecovery.request(user.email)
      assert_receive {:email, _}, 2_000
      refute_receive {:email, _}, 300
    end

    test "the route lets one request through per minute and says how long to wait" do
      user = google_user!()

      assert %{"status" => "ok", "retryAfter" => 60} = json_response(forgot(user.email), 200)
      assert_receive {:email, _}, 2_000

      again = forgot(user.email)
      assert %{"retryAfter" => wait} = json_response(again, 429)
      assert wait in 1..60
      assert [header] = Plug.Conn.get_resp_header(again, "retry-after")
      assert String.to_integer(header) == wait
      refute_receive {:email, _}, 300
    end

    test "the wait is the same for an address with no account and ignores case and spaces" do
      email = "#{uniq("ghost")}@example.com"
      assert json_response(forgot(email), 200)["retryAfter"] == 60
      assert json_response(forgot("  " <> String.upcase(email) <> " "), 429)["retryAfter"] in 1..60
    end

    test "a refused request does not extend the wait, and another address is not held" do
      a = "#{uniq("a")}@example.com"
      b = "#{uniq("b")}@example.com"
      forgot(a)
      %{"retryAfter" => first} = json_response(forgot(a), 429)
      %{"retryAfter" => second} = json_response(forgot(a), 429)
      assert second <= first
      assert json_response(forgot(b), 200)["status"] == "ok"
    end

    test "after the minute the same address may ask again" do
      email = "#{uniq("later")}@example.com"
      forgot(email)
      assert json_response(forgot(email), 429)

      skip_gap(email)

      assert json_response(forgot(email), 200)["status"] == "ok"
    end

    test "only the latest link works" do
      user = google_user!()
      PasswordRecovery.request(user.email)
      {_, old} = token_from_mail()

      from(t in PasswordToken, where: t.user_id == ^user.id)
      |> Repo.update_all(set: [inserted_at: ~U[2024-01-01 00:00:00Z]])

      PasswordRecovery.request(user.email)
      {_, fresh} = token_from_mail()

      assert json_response(reset(old), 410)
      assert json_response(reset(fresh), 200)
    end
  end

  describe "the migration: same account, new way in" do
    test "sets a password on the SAME user and keeps everything" do
      user = google_user!()
      {:ok, {old_session, _}} = Accounts.create_session(user)

      forgot(user.email)
      {_, token} = token_from_mail()

      assert %{"status" => "ok", "userId" => id} = json_response(reset(token), 200)
      assert id == user.id

      after_ = Repo.get!(User, user.id)
      assert after_.google_sub == user.google_sub, "Google identity is kept"
      assert after_.email == user.email
      assert after_.display_name == "Old Timer"
      assert after_.avatar_url == "https://example.com/a.png"
      assert after_.inserted_at == user.inserted_at
      assert after_.password_hash =~ "$argon2id$"
      assert Repo.aggregate(User, :count) == 1 + 0, "no second account was created"

      assert {:error, :invalid} == Accounts.get_user_by_session_token(old_session),
             "sessions opened before the change are closed"
    end

    test "then signs in with the e-mail and the new password, as the same user" do
      user = google_user!()
      forgot(user.email)
      {_, token} = token_from_mail()
      reset(token, "my new long password")

      by_email =
        post(build_conn(), "/auth/password/login", %{
          username: String.upcase(user.email),
          password: "my new long password",
          device: Accounts.DeviceChallenge.trust!(user)
        })

      assert %{"userId" => id, "token" => _} = json_response(by_email, 200)
      assert id == user.id
    end

    test "a Google account with no password that tries to sign in gets the e-mail" do
      user = google_user!()

      conn = post(build_conn(), "/auth/password/login", %{username: user.email, password: "whatever it was"})
      assert json_response(conn, 401)["error"] == "wrong username or password"

      {mail, _token} = token_from_mail()
      assert mail.subject =~ "Configure sua senha"
    end

    test "a wrong password on a migrated account is a plain failure and mails nothing" do
      {_user, email} = password_user!()

      conn = post(build_conn(), "/auth/password/login", %{username: email, password: "not the password"})
      assert json_response(conn, 401)["error"] == "wrong username or password"
      refute_receive {:email, _}, 300
    end

    test "an unknown e-mail on sign-in looks the same and mails nothing" do
      conn = post(build_conn(), "/auth/password/login", %{username: "ghost@example.com", password: "x"})
      assert json_response(conn, 401)["error"] == "wrong username or password"
      refute_receive {:email, _}, 300
    end
  end

  describe "token security" do
    setup do
      user = google_user!()
      forgot(user.email)
      {_, token} = token_from_mail()
      %{user: user, token: token}
    end

    test "only the hash is stored", %{token: token, user: user} do
      row = Repo.one!(from(t in PasswordToken, where: t.user_id == ^user.id))
      refute row.token_hash == token
      assert row.token_hash == :crypto.hash(:sha256, token) |> Base.url_encode64(padding: false)
      refute inspect(Repo.all(PasswordToken)) =~ token, "the raw token is nowhere in the table"
      assert byte_size(Base.url_decode64!(token, padding: false)) == 32
    end

    test "a link works once", %{token: token} do
      assert json_response(reset(token), 200)
      assert json_response(reset(token, "another passphrase here"), 410)
      assert json_response(post(build_conn(), "/auth/password/reset/check", %{token: token}), 410)
    end

    test "an expired link is refused", %{token: token, user: user} do
      from(t in PasswordToken, where: t.user_id == ^user.id)
      |> Repo.update_all(set: [expires_at: ~U[2024-01-01 00:00:00Z]])

      assert json_response(reset(token), 410)
      assert Repo.get!(User, user.id).password_hash == nil
    end

    test "an invented token is refused", %{user: user} do
      assert json_response(reset("not-a-real-token"), 410)
      assert json_response(reset(Base.url_encode64(:crypto.strong_rand_bytes(32), padding: false)), 410)
      assert Repo.get!(User, user.id).password_hash == nil
    end

    test "check says valid without using the link", %{token: token} do
      conn = post(build_conn(), "/auth/password/reset/check", %{token: token})
      assert %{"valid" => true, "purpose" => "setup"} = json_response(conn, 200)
      assert json_response(reset(token), 200)
    end

    test "a rejected password does not burn the link", %{token: token} do
      assert %{"fields" => %{"password" => _}} = json_response(reset(token, "short"), 422)

      assert %{"fields" => %{"password_confirmation" => _}} =
               json_response(reset(token, "a long enough passphrase", "something different"), 422)

      assert json_response(reset(token), 200)
    end

    test "the link dies if the account's e-mail changed meanwhile", %{token: token, user: user} do
      user |> Ecto.Changeset.change(email: "someone.else@example.com") |> Repo.update!()
      assert json_response(reset(token), 410)
    end

    test "the e-mail address cannot be changed through the flow", %{token: token, user: user} do
      post(build_conn(), "/auth/password/reset", %{
        token: token,
        password: "a brand new passphrase",
        password_confirmation: "a brand new passphrase",
        email: "attacker@example.com"
      })

      assert Repo.get!(User, user.id).email == user.email
    end

    test "using the link never creates an account", %{token: token} do
      before = Repo.aggregate(User, :count)
      reset(token)
      reset(token)
      assert Repo.aggregate(User, :count) == before
    end
  end

  describe "limits" do
    test "an address is mailed at most 3 times an hour, and the answer never changes" do
      user = google_user!()

      age_tokens = fn ->
        from(t in PasswordToken, where: t.user_id == ^user.id)
        |> Repo.update_all(set: [inserted_at: ~U[2024-01-01 00:00:00Z]])
      end

      # The first three are mailed (the one-minute pause between mails is skipped by
      # ageing the old tokens), every answer is the same...
      for _ <- 1..3 do
        assert %{"status" => "ok"} = json_response(forgot(user.email), 200)
        assert_receive {:email, _}, 2_000
        age_tokens.()
        skip_gap(user.email)
      end

      # ...and from the fourth on the per-address limit holds, still answering "ok".
      for _ <- 1..3 do
        assert %{"status" => "ok"} = json_response(forgot(user.email), 200)
        skip_gap(user.email)
      end

      refute_receive {:email, _}, 500
    end
  end

  describe "registration with an e-mail" do
    test "stores the address lowercased, unverified, and signs the person in" do
      invite = invite_code()

      conn =
        post(build_conn(), "/auth/password/register", %{
          username: "newcomer",
          email: " New.Comer@Example.com ",
          password: "correct horse battery",
          password_confirmation: "correct horse battery",
          invite_code: invite
        })

      assert %{"userId" => id} = json_response(conn, 201)
      user = Repo.get!(User, id)
      assert user.email == "new.comer@example.com"
      assert user.email_verified_at == nil
    end

    test "refuses a mismatched confirmation" do
      conn =
        post(build_conn(), "/auth/password/register", %{
          username: "newcomer2",
          email: "n2@example.com",
          password: "correct horse battery",
          password_confirmation: "correct horse batterX",
          invite_code: invite_code()
        })

      assert %{"fields" => %{"password_confirmation" => _}} = json_response(conn, 422)
    end

    test "cannot take the e-mail of an existing (Google) account" do
      old = google_user!()

      conn =
        post(build_conn(), "/auth/password/register", %{
          username: "thief",
          email: old.email,
          password: "correct horse battery",
          invite_code: invite_code()
        })

      assert %{"fields" => %{"email" => _}} = json_response(conn, 422)
      assert Repo.get!(User, old.id).password_hash == nil
    end

    test "an address nobody verified cannot be turned into a setup link" do
      invite = invite_code()

      post(build_conn(), "/auth/password/register", %{
        username: "squatter",
        email: "victim@example.com",
        password: "correct horse battery",
        invite_code: invite
      })

      # The squatter has a password, so this is a reset (needs the mailbox), never a takeover.
      forgot("victim@example.com")
      {mail, _} = token_from_mail()
      assert mail.to |> hd() |> elem(1) == "victim@example.com"
    end
  end

  describe "sign-in by e-mail" do
    test "works for accounts that registered with one, case-insensitively" do
      {user, email} = password_user!()

      conn =
        post(build_conn(), "/auth/password/login", %{
          username: String.upcase(email),
          password: "correct horse battery",
          device: Accounts.DeviceChallenge.trust!(user)
        })

      assert json_response(conn, 200)["userId"] == user.id
    end

    test "still works with a username" do
      {user, _} = password_user!()

      conn =
        post(build_conn(), "/auth/password/login", %{
          username: user.username,
          password: "correct horse battery",
          device: Accounts.DeviceChallenge.trust!(user)
        })

      assert json_response(conn, 200)["userId"] == user.id
    end
  end

  describe "concurrency" do
    # Sandbox off: every task gets its own connection, rows are really committed.
    setup do
      Ecto.Adapters.SQL.Sandbox.mode(Repo, :auto)

      on_exit(fn ->
        Repo.delete_all(from(u in User, where: like(u.email, "race%@example.com")))
        Ecto.Adapters.SQL.Sandbox.mode(Repo, :manual)
      end)
    end

    test "ten simultaneous uses of one link: exactly one wins" do
      user =
        %User{}
        |> User.changeset(%{
          email: "race#{System.unique_integer([:positive])}@example.com",
          google_sub: uniq("racesub"),
          display_name: "Racer"
        })
        |> Repo.insert!()
        |> Ecto.Changeset.change(email_verified_at: ~U[2024-01-01 00:00:00Z])
        |> Repo.update!()

      :ok = PasswordRecovery.process(user.email, [])
      assert_receive {:email, email}, 2_000
      [_, token] = Regex.run(~r{#token=([A-Za-z0-9_-]+)}, email.text_body)

      results =
        1..10
        |> Task.async_stream(
          fn i ->
            PasswordRecovery.consume(token, %{
              password: "winner number #{i} passphrase",
              password_confirmation: "winner number #{i} passphrase"
            })
          end,
          max_concurrency: 10,
          timeout: 60_000
        )
        |> Enum.map(fn {:ok, r} -> r end)

      assert Enum.count(results, &match?({:ok, _}, &1)) == 1
      assert Enum.count(results, &(&1 == {:error, :invalid})) == 9
      assert Repo.get!(User, user.id).password_hash =~ "$argon2id$"
      assert Repo.aggregate(from(u in User, where: u.id == ^user.id), :count) == 1
    end
  end
end
