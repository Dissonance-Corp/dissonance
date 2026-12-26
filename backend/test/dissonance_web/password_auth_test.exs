defmodule DissonanceWeb.PasswordAuthTest do
  # Not async: some cases flip the REGISTRATION env var.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers

  setup do
    System.delete_env("REGISTRATION")
    System.delete_env("SERVER_INVITE_SIGNUP")
    on_exit(fn -> Enum.each(~w(REGISTRATION SERVER_INVITE_SIGNUP), &System.delete_env/1) end)
    :ok
  end

  defp uniq(prefix), do: "#{prefix}#{System.unique_integer([:positive])}"

  defp register(params), do: post(build_conn(), "/auth/password/register", params)
  defp login(params), do: post(build_conn(), "/auth/password/login", params)

  defp existing_user! do
    %User{}
    |> User.changeset(%{
      email: "#{uniq("u")}@example.com",
      google_sub: uniq("sub"),
      display_name: "Someone"
    })
    |> Dissonance.Repo.insert!()
  end

  defp admin! do
    existing_user!()
    |> Ecto.Changeset.change(role: "admin")
    |> Dissonance.Repo.update!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp authed(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> put_req_header("authorization", "Bearer " <> token)
  end

  describe "bootstrap" do
    test "the first account needs the setup code from the log" do
      assert Accounts.bootstrap?()

      assert %{"error" => "the first account needs the setup code from the server log"} =
               register(%{username: "Stranger", password: "correct horse battery"}) |> json_response(403)

      assert %{"error" => "that setup code isn't right"} =
               register(%{username: "Stranger", password: "correct horse battery", invite_code: "AAAA-BBBB-CCCC"})
               |> json_response(403)

      assert Accounts.bootstrap?(), "nobody got in"
    end

    test "a stable setup code, same shape as an invite, and logged only while empty" do
      assert Accounts.setup_code() =~ ~r/\A[2-9A-HJKMNP-Z]{4}-[2-9A-HJKMNP-Z]{4}-[2-9A-HJKMNP-Z]{4}\z/
      assert Accounts.setup_code() == Accounts.setup_code()

      log = ExUnit.CaptureLog.capture_log(fn -> Accounts.log_setup_code() end)
      assert log =~ Accounts.setup_code()

      existing_user!()
      refute ExUnit.CaptureLog.capture_log(fn -> Accounts.log_setup_code() end) =~ Accounts.setup_code()
    end

    test "first account with the setup code becomes the platform owner" do
      assert Accounts.bootstrap?()
      # Typed by hand: lowercase and spaces around are fine.
      code = " " <> String.downcase(Accounts.setup_code()) <> " "
      conn = register(%{username: "Founder", password: "correct horse battery", invite_code: code})
      body = json_response(conn, 201)
      assert is_binary(body["token"])
      user = Dissonance.Repo.get!(User, body["userId"])
      assert user.role == "owner"
      assert user.username == "founder", "stored lowercased"
      assert user.display_name == "founder", "defaults to the username"
      assert user.password_hash =~ "$argon2id$"
      refute Accounts.bootstrap?()
    end
  end

  describe "invite mode (default)" do
    setup do
      existing_user!()
      :ok
    end

    test "requires a valid, unused invite" do
      assert json_response(register(%{username: uniq("a"), password: "long enough pw"}), 403)[
               "error"
             ] =~ "invite"

      assert json_response(
               register(%{username: uniq("a"), password: "long enough pw", invite_code: "NOPE"}),
               403
             )["error"] =~ "doesn't exist"

      {:ok, invite} = Accounts.create_account_invite(admin!(), %{"max_uses" => 1})
      ok = register(%{username: uniq("a"), password: "long enough pw", invite_code: invite.code})
      assert json_response(ok, 201)["token"]

      again =
        register(%{username: uniq("a"), password: "long enough pw", invite_code: invite.code})

      assert json_response(again, 403)["error"] =~ "expired or was already used"
    end

    test "expired invites are refused" do
      {:ok, invite} = Accounts.create_account_invite(admin!(), %{"max_uses" => 5})

      invite
      |> Ecto.Changeset.change(
        expires_at: DateTime.utc_now() |> DateTime.add(-60) |> DateTime.truncate(:second)
      )
      |> Dissonance.Repo.update!()

      conn =
        register(%{username: uniq("a"), password: "long enough pw", invite_code: invite.code})

      assert json_response(conn, 403)
    end

    test "a failed registration doesn't burn the invite" do
      {:ok, invite} = Accounts.create_account_invite(admin!(), %{"max_uses" => 1})
      bad = register(%{username: "x", password: "short", invite_code: invite.code})
      fields = json_response(bad, 422)["fields"]
      assert fields["username"] && fields["password"]
      ok = register(%{username: uniq("a"), password: "long enough pw", invite_code: invite.code})
      assert json_response(ok, 201)
    end

    test "usernames are unique case-insensitively" do
      {:ok, invite} = Accounts.create_account_invite(admin!(), %{"max_uses" => 2})
      name = uniq("dup")

      assert json_response(
               register(%{username: name, password: "long enough pw", invite_code: invite.code}),
               201
             )

      conn =
        register(%{
          username: String.upcase(name),
          password: "long enough pw",
          invite_code: invite.code
        })

      assert json_response(conn, 422)["fields"]["username"]
    end
  end

  describe "single-use invites" do
    setup do
      existing_user!()
      %{admin: admin!()}
    end

    test "records who used it and when; the code is then spent", %{admin: admin} do
      {:ok, invite} = Accounts.create_account_invite(admin, %{})
      assert invite.max_uses == 1, "single use by default"
      assert is_nil(invite.used_by_id) and is_nil(invite.used_at)

      body = register(%{username: uniq("a"), password: "long enough pw", invite_code: invite.code})
      user_id = json_response(body, 201)["userId"]

      used = Dissonance.Repo.get!(Accounts.AccountInvite, invite.id)
      assert used.uses == 1
      assert used.used_by_id == user_id
      assert %DateTime{} = used.used_at

      listed =
        json_response(get(authed(admin), "/api/admin/account-invites"), 200)["data"]
        |> Enum.find(&(&1["id"] == invite.id))

      assert listed["usedBy"]["id"] == user_id
      assert listed["usedAt"]
      assert listed["createdBy"]["id"] == admin.id
    end

    test "the code is accepted in any case and with stray spaces", %{admin: admin} do
      {:ok, invite} = Accounts.create_account_invite(admin, %{})
      typed = "  " <> String.downcase(invite.code) <> " "
      conn = register(%{username: uniq("a"), password: "long enough pw", invite_code: typed})
      assert json_response(conn, 201)
    end

    test "a revoked invite no longer works", %{admin: admin} do
      {:ok, invite} = Accounts.create_account_invite(admin, %{})
      assert response(delete(authed(admin), "/api/admin/account-invites/#{invite.id}"), 204)

      conn = register(%{username: uniq("a"), password: "long enough pw", invite_code: invite.code})
      assert json_response(conn, 403)["error"] =~ "doesn't exist"
    end

    test "a rejected sign-up (bad password) leaves the invite untouched", %{admin: admin} do
      {:ok, invite} = Accounts.create_account_invite(admin, %{})
      bad = register(%{username: uniq("a"), password: "short", invite_code: invite.code})
      assert json_response(bad, 422)

      unused = Dissonance.Repo.get!(Accounts.AccountInvite, invite.id)
      assert unused.uses == 0 and is_nil(unused.used_by_id) and is_nil(unused.used_at)
    end

    test "the database refuses an invite used beyond its limit", %{admin: admin} do
      {:ok, invite} = Accounts.create_account_invite(admin, %{})
      changeset = Ecto.Changeset.change(invite, uses: 2) |> Accounts.AccountInvite.changeset(%{})

      # The constraint is real (it turns into a changeset error instead of a crash).
      assert {:error, cs} = Dissonance.Repo.update(changeset)
      assert {"is invalid", meta} = cs.errors[:uses]
      assert meta[:constraint_name] == "uses_within_max"
    end

    test "simultaneous sign-ups with one single-use code: exactly one gets in", %{admin: admin} do
      {:ok, invite} = Accounts.create_account_invite(admin, %{})
      parent = self()

      results =
        1..6
        |> Task.async_stream(
          fn _ ->
            # Each task needs the sandbox connection of the test.
            Ecto.Adapters.SQL.Sandbox.allow(Dissonance.Repo, parent, self())

            Accounts.register_with_password(%{
              "username" => uniq("race"),
              "password" => "long enough pw",
              "invite_code" => invite.code
            })
          end,
          max_concurrency: 6,
          timeout: 30_000
        )
        |> Enum.map(fn {:ok, r} -> r end)

      assert Enum.count(results, &match?({:ok, _}, &1)) == 1
      assert Enum.count(results, &(&1 == {:error, :invite_used_up})) == 5

      spent = Dissonance.Repo.get!(Accounts.AccountInvite, invite.id)
      assert spent.uses == 1

      assert Dissonance.Repo.aggregate(from(u in User, where: like(u.username, "race%")), :count) ==
               1
    end

    test "an invite with a limit above one is used up exactly at the limit", %{admin: admin} do
      {:ok, invite} = Accounts.create_account_invite(admin, %{"max_uses" => 2})
      ok = fn -> register(%{username: uniq("a"), password: "long enough pw", invite_code: invite.code}).status end
      assert [201, 201, 403] == [ok.(), ok.(), ok.()]
    end
  end

  describe "sign-up with a chat server's invite" do
    setup do
      owner = existing_user!()
      {:ok, server} = Servers.create_server(owner, %{name: "Gaming Night"})
      {:ok, invite} = Servers.create_invite(server, owner, max_uses: 1)
      System.put_env("SERVER_INVITE_SIGNUP", "on")
      %{owner: owner, server: server, invite: invite}
    end

    defp sign_up(code, extra \\ %{}) do
      register(Map.merge(%{username: uniq("n"), password: "long enough pw", invite_code: code}, extra))
    end

    defp refused(code), do: json_response(sign_up(code), 403)["error"]

    test "is refused unless the instance allows it", %{invite: invite} do
      System.delete_env("SERVER_INVITE_SIGNUP")
      assert refused(invite.code) =~ "doesn't exist"
      assert Servers.get_invite_by_code(invite.code).uses == 0
    end

    test "creates the account already in the server, and spends the invite", %{
      owner: owner,
      server: server,
      invite: invite
    } do
      body = json_response(sign_up(" " <> invite.code <> " "), 201)
      assert body["serverId"] == server.id

      user = Dissonance.Repo.get!(User, body["userId"])
      assert user.role == "member"
      member = Servers.get_membership(server, user)
      assert member.invited_by_id == owner.id
      assert member.invite_code == invite.code

      assert Servers.get_invite_by_code(invite.code).uses == 1
      assert refused(invite.code) =~ "expired or was already used"
    end

    test "a native app gets the e-mailed code step, already in the server", %{server: server, invite: invite} do
      name = uniq("n")
      conn = sign_up(invite.code, %{username: name, email: "#{name}@example.com", device: ""})
      assert conn.status in [201, 202]
      assert Servers.member?(server, Accounts.get_user_by_login(name))
    end

    test "a refused sign-up neither spends the invite nor joins", %{server: server, invite: invite} do
      before = Dissonance.Plans.member_count(server.id)
      assert json_response(sign_up(invite.code, %{password: "short"}), 422)
      assert Servers.get_invite_by_code(invite.code).uses == 0
      assert Dissonance.Plans.member_count(server.id) == before
    end

    test "expired or unknown codes are refused, and case matters", %{invite: invite} do
      assert refused("nope-nope") =~ "doesn't exist"
      assert refused(swap_case(invite.code)) =~ "doesn't exist"

      past = DateTime.utc_now() |> DateTime.add(-60) |> DateTime.truncate(:second)
      invite |> Ecto.Changeset.change(expires_at: past) |> Dissonance.Repo.update!()
      assert refused(invite.code) =~ "expired"
    end

    test "not with the invite of a guest or of somebody suspended", %{owner: owner, invite: invite} do
      now = DateTime.utc_now() |> DateTime.truncate(:second)
      owner |> Ecto.Changeset.change(suspended_at: now) |> Dissonance.Repo.update!()
      assert refused(invite.code) =~ "doesn't exist"

      owner
      |> Ecto.Changeset.change(suspended_at: nil, home_domain: "elsewhere.example", home_user_id: Ecto.UUID.generate())
      |> Dissonance.Repo.update!()

      assert refused(invite.code) =~ "doesn't exist"
    end

    test "not while registration is closed, nor for the first account", %{invite: invite} do
      System.put_env("REGISTRATION", "closed")
      assert refused(invite.code) =~ "isn't accepting"
    end

    test "a full server refuses, and no account is left behind", %{server: server, invite: invite} do
      before = Application.get_env(:dissonance, Dissonance.Plans, [])
      Application.put_env(:dissonance, Dissonance.Plans, billing: true)
      on_exit(fn -> Application.put_env(:dissonance, Dissonance.Plans, before) end)
      server |> Ecto.Changeset.change(plan: "free") |> Dissonance.Repo.update!()
      for _ <- 2..10, do: {:ok, _} = Servers.add_member(server, existing_user!())

      name = uniq("late")
      assert %{"error" => "plan_limit", "max" => 10} = json_response(sign_up(invite.code, %{username: name}), 403)
      refute Accounts.get_user_by_login(name)
      assert Servers.get_invite_by_code(invite.code).uses == 0
    end

    defp swap_case(code) do
      for <<c <- code>>, into: "" do
        cond do
          c in ?a..?z -> <<c - 32>>
          c in ?A..?Z -> <<c + 32>>
          true -> <<c>>
        end
      end
    end
  end

  describe "registration modes" do
    setup do
      existing_user!()
      :ok
    end

    test "open needs no invite" do
      System.put_env("REGISTRATION", "open")
      assert json_response(register(%{username: uniq("o"), password: "long enough pw"}), 201)
    end

    test "closed refuses everyone (even with an invite)" do
      {:ok, invite} = Accounts.create_account_invite(admin!(), %{})
      System.put_env("REGISTRATION", "closed")

      conn =
        register(%{username: uniq("c"), password: "long enough pw", invite_code: invite.code})

      assert json_response(conn, 403)["error"] =~ "isn't accepting"
    end
  end

  describe "login" do
    setup do
      System.put_env("REGISTRATION", "open")
      existing_user!()
      name = uniq("login")
      json_response(register(%{username: name, password: "correct horse battery"}), 201)
      %{name: name}
    end

    test "right password → token that works on /api/me", %{name: name} do
      body =
        json_response(
          login(%{username: String.upcase(name), password: "correct horse battery"}),
          200
        )

      me =
        build_conn()
        |> put_req_header("authorization", "Bearer " <> body["token"])
        |> get("/api/me")

      data = json_response(me, 200)["data"]
      assert data["username"] == name
      assert data["email"] == nil
    end

    test "wrong password and unknown user get the same answer", %{name: name} do
      a = json_response(login(%{username: name, password: "wrong wrong wrong"}), 401)
      b = json_response(login(%{username: uniq("ghost"), password: "whatever pw"}), 401)
      assert a == b
    end

    test "per-username throttle after 10 attempts", %{name: name} do
      # PlugAttack counts in fixed 5-minute windows aligned to the clock (00:15, 00:20…).
      # If a boundary falls inside the burst the count restarts and the 11th attempt
      # gets through, so run the burst once more: it can't straddle a second boundary.
      burst = fn ->
        for _ <- 1..10, do: login(%{username: name, password: "wrong wrong wrong"})
        login(%{username: name, password: "correct horse battery"})
      end

      conn = burst.()
      conn = if conn.status == 429, do: conn, else: burst.()
      assert json_response(conn, 429)["error"] =~ "too many"
    end
  end

  describe "the per-account lock" do
    setup do
      n = System.unique_integer([:positive])

      user =
        Dissonance.Repo.insert!(%User{
          username: "lock#{n}",
          email: "lock#{n}@example.com",
          display_name: "Ana",
          password_hash: Argon2.hash_pwd_salt("correct horse battery")
        })

      %{user: user}
    end

    # Fixed 5-minute windows (see the throttle test above): a burst that straddles a boundary
    # restarts the count, so it runs once more and can't straddle a second one.
    defp locked_after(burst) do
      conn = burst.()
      if conn.status == 429, do: conn, else: burst.()
    end

    test "the username and the e-mail share one count", %{user: user} do
      conn =
        locked_after(fn ->
          for _ <- 1..5, do: login(%{username: user.username, password: "wrong wrong wrong"})
          for _ <- 1..5, do: login(%{username: String.upcase(user.email), password: "wrong wrong wrong"})
          login(%{username: user.email, password: "wrong wrong wrong"})
        end)

      assert json_response(conn, 429)["error"] =~ "too many attempts for this account"
    end

    test "a stranger's guesses don't lock the owner out of a device the account trusts", %{user: user} do
      locked_after(fn ->
        for _ <- 1..10, do: login(%{username: user.username, password: "wrong wrong wrong"})
        login(%{username: user.username, password: "wrong wrong wrong"})
      end)

      # Locked for anyone else, the right password included.
      assert login(%{username: user.username, password: "correct horse battery"}) |> json_response(429)

      # The owner's app (native: `device`) and browser (device cookie) still get in.
      secret = Accounts.DeviceChallenge.trust!(user)

      assert %{"token" => _} =
               login(%{username: user.username, password: "correct horse battery", device: secret})
               |> json_response(200)

      assert %{"userId" => _} =
               build_conn()
               |> put_req_header("origin", "http://localhost:5173")
               |> put_req_cookie("_dissonance_device", secret)
               |> post("/auth/password/login", %{username: user.username, password: "correct horse battery"})
               |> json_response(200)

      # A device secret of another account is no key.
      other = existing_user!()
      foreign = Accounts.DeviceChallenge.trust!(other)

      assert login(%{username: user.username, password: "correct horse battery", device: foreign})
             |> json_response(429)
    end
  end

  describe "admin invites + health + friends" do
    test "admins mint and list invites; members can't" do
      admin = admin!()

      created =
        json_response(
          post(authed(admin), "/api/admin/account-invites", %{max_uses: 3, note: "for Ana"}),
          201
        )

      assert created["data"]["code"] =~ ~r/\A[2-9A-Z]{4}-[2-9A-Z]{4}-[2-9A-Z]{4}\z/
      assert created["data"]["maxUses"] == 3
      list = json_response(get(authed(admin), "/api/admin/account-invites"), 200)["data"]
      assert Enum.any?(list, &(&1["id"] == created["data"]["id"]))

      member = existing_user!()
      assert post(authed(member), "/api/admin/account-invites", %{}).status in [401, 403]
    end

    test "/health advertises sign-in methods" do
      body = json_response(get(build_conn(), "/health"), 200)
      assert body["app"] == "dissonance"
      assert body["auth"]["password"] == true
      assert body["auth"]["registration"] == "invite"
      assert is_boolean(body["auth"]["bootstrap"])
    end

    test "friend requests find password users by username" do
      System.put_env("REGISTRATION", "open")
      existing_user!()
      name = uniq("pal")
      json_response(register(%{username: name, password: "long enough pw"}), 201)
      requester = existing_user!()
      assert {:ok, _} = Dissonance.Friendships.send_request(requester, "@" <> String.upcase(name))

      assert {:error, :user_not_found} =
               Dissonance.Friendships.send_request(requester, "not-a-uuid-or-user")
    end
  end

  describe "rate limit client ip" do
    alias DissonanceWeb.AuthRateLimit

    test "ignores X-Forwarded-For unless TRUST_PROXY" do
      conn = build_conn() |> put_req_header("x-forwarded-for", "6.6.6.6, 10.1.2.3")
      assert AuthRateLimit.client_ip(conn) == "127.0.0.1"
    end

    test "with TRUST_PROXY uses the proxy-appended (last) entry, not the forgeable first" do
      System.put_env("TRUST_PROXY", "true")
      on_exit(fn -> System.delete_env("TRUST_PROXY") end)
      conn = build_conn() |> put_req_header("x-forwarded-for", "6.6.6.6, 10.1.2.3")
      assert AuthRateLimit.client_ip(conn) == "10.1.2.3"
    end
  end
end
