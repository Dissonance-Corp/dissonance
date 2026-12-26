defmodule Dissonance.FederationGuestsTest.Home do
  @moduledoc "A guest's home instance, on 127.0.0.1: its card, and a picture under /uploads."
  use Plug.Router

  plug :match
  plug :dispatch

  get "/api/federation/instance" do
    conn
    |> put_resp_content_type("application/json")
    |> send_resp(200, Jason.encode!(:persistent_term.get({__MODULE__, :card})))
  end

  get "/uploads/ana.png" do
    conn
    |> put_resp_content_type("image/png")
    |> send_resp(200, :persistent_term.get({__MODULE__, :png}))
  end
end

defmodule Dissonance.FederationGuestsTest do
  @moduledoc """
  Guests (docs/federation.md section 7, step 3). This instance (`a.test`) is both sides: the
  visited one, for a person whose home is `FederationGuestsTest.Home` (on 127.0.0.1), and the
  home of its own people asking for identity tokens.
  """
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query

  alias Dissonance.{Accounts, Federation, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation.{Guests, Inbox, Keys, Outbox, Peers}
  alias Dissonance.FederationGuestsTest.Home

  setup do
    before = Application.get_env(:dissonance, Federation)

    Application.put_env(:dissonance, Federation,
      mode: :allowlist,
      domain: "a.test",
      insecure_http: true
    )

    on_exit(fn -> Application.put_env(:dissonance, Federation, before) end)

    {:ok, pid} =
      start_supervised({Bandit, plug: Home, scheme: :http, ip: {127, 0, 0, 1}, port: 0})

    {:ok, {_ip, port}} = ThousandIsland.listener_info(pid)
    domain = "127.0.0.1:#{port}"
    {public, private} = :crypto.generate_key(:eddsa, :ed25519)

    :persistent_term.put({Home, :card}, %{
      protocol: "dissonance-federation",
      versions: [1],
      domain: domain,
      keys: [%{id: Keys.key_id(public), publicKey: Base.url_encode64(public, padding: false)}]
    })

    :persistent_term.put(
      {Home, :png},
      Image.new!(16, 16, color: :red) |> Image.write!(:memory, suffix: ".png")
    )

    {:ok, _} = Peers.add(domain, nil, nil)

    %{domain: domain, public: public, private: private}
  end

  # An identity token as the home instance makes it.
  defp token(ctx, overrides \\ %{}) do
    now = System.os_time(:second)

    claims =
      Map.merge(
        %{
          "iss" => ctx.domain,
          "aud" => "a.test",
          "sub" => "home-account-1",
          "use" => "guest",
          "jti" => Base.url_encode64(:crypto.strong_rand_bytes(18), padding: false),
          "iat" => now,
          "exp" => now + 120,
          "username" => "ana",
          "displayName" => "Ana"
        },
        Map.delete(overrides, :key)
      )

    header = %{"alg" => "EdDSA", "typ" => "JWT", "kid" => Keys.key_id(ctx.public)}
    signed = b64(Jason.encode!(header)) <> "." <> b64(Jason.encode!(claims))

    signed <>
      "." <>
      b64(:crypto.sign(:eddsa, :none, signed, [Map.get(overrides, :key, ctx.private), :ed25519]))
  end

  defp b64(bytes), do: Base.url_encode64(bytes, padding: false)

  defp guest_conn(ctx, overrides \\ %{}) do
    %{"token" => session} =
      build_conn()
      |> post("/api/federation/guest-session", %{token: token(ctx, overrides)})
      |> json_response(200)

    build_conn() |> put_req_header("authorization", "Bearer " <> session)
  end

  defp local_user(attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(
      Map.merge(
        %{email: "g_#{n}@example.com", google_sub: "g_sub_#{n}", display_name: "Local #{n}"},
        attrs
      )
    )
    |> Ecto.Changeset.put_change(:username, "local#{n}")
    |> Repo.insert!()
  end

  describe "a guest signs in" do
    test "with a valid token: a guest account named after its home, and a 24-hour session", ctx do
      body =
        build_conn()
        |> post("/api/federation/guest-session", %{token: token(ctx)})
        |> json_response(200)

      assert %{
               "token" => session,
               "user" => %{"username" => username, "displayName" => "Ana", "homeDomain" => home}
             } = body

      assert username == "ana@" <> ctx.domain
      assert home == ctx.domain

      {:ok, expires, _} = DateTime.from_iso8601(body["expiresAt"])
      assert_in_delta DateTime.diff(expires, DateTime.utc_now()), 24 * 3600, 60

      me =
        build_conn()
        |> put_req_header("authorization", "Bearer " <> session)
        |> get("/api/me")
        |> json_response(200)

      assert me["data"]["id"] == body["user"]["id"]
    end

    test "again later: the same account, its name refreshed; a token works only once", ctx do
      guest_conn(ctx)
      guest_conn(ctx, %{"displayName" => "Ana Maria"})

      assert [%User{display_name: "Ana Maria"}] =
               Repo.all(from u in User, where: u.home_domain == ^ctx.domain)

      reused = token(ctx)

      assert build_conn()
             |> post("/api/federation/guest-session", %{token: reused})
             |> json_response(200)

      assert build_conn()
             |> post("/api/federation/guest-session", %{token: reused})
             |> json_response(401) == %{"error" => "replayed"}
    end

    test "a token for another instance, expired, too long-lived, or not signed by the home's key is refused",
         ctx do
      now = System.os_time(:second)
      {_, other_private} = :crypto.generate_key(:eddsa, :ed25519)

      for {overrides, error} <- [
            {%{"aud" => "b.test"}, "wrong_audience"},
            {%{"exp" => now - 1}, "expired"},
            {%{"exp" => now + 3600}, "invalid"},
            {%{"use" => "something"}, "invalid"},
            {%{"username" => "Not Valid!"}, "invalid"},
            {%{key: other_private}, "bad_signature"}
          ] do
        assert build_conn()
               |> post("/api/federation/guest-session", %{token: token(ctx, overrides)})
               |> json_response(401) ==
                 %{"error" => error},
               inspect(overrides)
      end

      assert build_conn()
             |> post("/api/federation/guest-session", %{token: "not.a.token"})
             |> json_response(401)
    end

    test "from an instance this one doesn't talk to, or with federation off, it is refused",
         ctx do
      {:ok, _} = Peers.set_status(Peers.get(ctx.domain), "blocked")

      assert build_conn()
             |> post("/api/federation/guest-session", %{token: token(ctx)})
             |> json_response(403) == %{"error" => "not_allowed"}

      Application.put_env(:dissonance, Federation, mode: :off, domain: "a.test")

      assert build_conn()
             |> post("/api/federation/guest-session", %{token: token(ctx)})
             |> json_response(404)
    end

    test "the picture is copied from home, re-encoded, and served from here", ctx do
      guest_conn(ctx, %{"avatar" => "http://#{ctx.domain}/uploads/ana.png"})
      guest = Repo.get_by!(User, home_domain: ctx.domain)
      assert "/uploads/" <> _ = guest.avatar_url
      assert guest.home_avatar_source == "http://#{ctx.domain}/uploads/ana.png"
      File.rm(Path.join(Path.expand("priv/static"), guest.avatar_url))

      # A picture anywhere else than its home's uploads is not fetched.
      guest_conn(ctx, %{"avatar" => "http://evil.test/x.png"})
      assert Repo.reload(guest).home_avatar_source == "http://#{ctx.domain}/uploads/ana.png"
    end
  end

  describe "what a guest may do" do
    test "join a server by invite, unless its owner keeps guests out", ctx do
      owner = local_user()
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
      {:ok, invite} = Servers.create_invite(server, owner)

      guest = guest_conn(ctx)
      assert guest |> post("/api/servers/join", %{code: invite.code}) |> json_response(200)

      {:ok, closed} = Servers.create_server(owner, %{name: "Fechado"})
      {:ok, _} = Servers.update_server(closed, %{allow_guests: false})
      {:ok, invite} = Servers.create_invite(closed, owner)

      assert guest_conn(ctx)
             |> post("/api/servers/join", %{code: invite.code})
             |> json_response(403) == %{"error" => "guests_not_allowed"}
    end

    test "not what belongs to their home: friends, direct messages, encryption, two-factor, creating servers",
         ctx do
      guest = guest_conn(ctx)

      for {method, path} <- [
            {:get, "/api/friends"},
            {:get, "/api/dm"},
            {:get, "/api/e2ee/device"},
            {:get, "/api/me/2fa"},
            {:get, "/api/me/sessions"},
            {:post, "/api/servers"},
            {:post, "/api/federation/identity-token"}
          ] do
        assert guest |> dispatch(@endpoint, method, path, %{}) |> json_response(403) == %{
                 "error" => "guest"
               },
               path
      end

      assert guest |> patch("/api/me", %{display_name: "Outra"}) |> json_response(403) == %{
               "error" => "guest"
             }

      assert guest |> patch("/api/me", %{status: "dnd"}) |> json_response(200)
    end

    test "never through a cookie", ctx do
      %{"token" => session} =
        build_conn()
        |> post("/api/federation/guest-session", %{token: token(ctx)})
        |> json_response(200)

      assert build_conn()
             |> init_test_session(%{token: session})
             |> get("/api/me")
             |> json_response(401)
    end

    test "its home ending its sessions ends them here", ctx do
      guest = guest_conn(ctx)
      assert guest |> get("/api/me") |> json_response(200)

      assert :ok =
               Inbox.receive_item(ctx.domain, %{
                 "id" => "r1",
                 "kind" => "guest.revoke",
                 "body" => %{"account" => "home-account-1"}
               })

      assert guest |> get("/api/me") |> json_response(401)
    end

    test "blocking, pausing or removing their home ends them here", ctx do
      for action <- [:blocked, :paused, :removed] do
        guest = guest_conn(ctx)
        id = Repo.get_by!(User, home_domain: ctx.domain, home_user_id: "home-account-1").id
        assert guest |> get("/api/me") |> json_response(200)
        assert Repo.exists?(from s in Dissonance.Accounts.Session, where: s.user_id == ^id)

        peer = Peers.get(ctx.domain)

        case action do
          :removed -> {:ok, _} = Peers.delete(peer)
          status -> {:ok, _} = Peers.set_status(peer, to_string(status))
        end

        refute Repo.exists?(from s in Dissonance.Accounts.Session, where: s.user_id == ^id)
        assert guest |> get("/api/me") |> json_response(401)
        {:ok, _} = Peers.add(ctx.domain, nil, nil)
      end
    end

    test "a session left while their home is not allowed doesn't hold", ctx do
      guest = guest_conn(ctx)
      assert guest |> get("/api/me") |> json_response(200)

      # As if the row changed under it: the check is on each request, not only on the change.
      Repo.update_all(from(p in Dissonance.Federation.Peer, where: p.domain == ^ctx.domain),
        set: [status: "blocked"]
      )

      assert guest |> get("/api/me") |> json_response(401)

      Repo.update_all(from(p in Dissonance.Federation.Peer, where: p.domain == ^ctx.domain),
        set: [status: "allowed"]
      )

      assert guest |> get("/api/me") |> json_response(200)
      Application.put_env(:dissonance, Federation, mode: :off, domain: "a.test")
      assert guest |> get("/api/me") |> json_response(401)
    end
  end

  describe "the home side" do
    test "a signed-in person gets a token for an instance this one talks to, and it is remembered",
         ctx do
      user = local_user()
      {:ok, {session, _}} = Accounts.create_session(user)
      conn = build_conn() |> put_req_header("authorization", "Bearer " <> session)

      %{"token" => token} =
        conn
        |> post("/api/federation/identity-token", %{audience: ctx.domain})
        |> json_response(200)

      [h, c, s] = String.split(token, ".")
      claims = c |> Base.url_decode64!(padding: false) |> Jason.decode!()
      assert %{"iss" => "a.test", "aud" => aud, "sub" => sub, "use" => "guest"} = claims
      assert {aud, sub} == {ctx.domain, user.id}
      assert claims["exp"] - claims["iat"] == 120

      assert Keys.valid?(
               h <> "." <> c,
               Base.url_decode64!(s, padding: false),
               Keys.current().public_key
             )

      assert %{"data" => [%{"domain" => d}]} =
               conn |> get("/api/federation/connections") |> json_response(200)

      assert d == ctx.domain

      assert conn
             |> post("/api/federation/identity-token", %{audience: "nowhere.test"})
             |> json_response(403) == %{"error" => "not_allowed"}

      assert conn
             |> post("/api/federation/identity-token", %{audience: "a.test"})
             |> json_response(422) == %{"error" => "self"}
    end

    test "the web is told where to send the person: the instance's web app, also by its host",
         ctx do
      user = local_user()
      {:ok, {session, _}} = Accounts.create_session(user)
      conn = build_conn() |> put_req_header("authorization", "Bearer " <> session)

      # No `web` on the card: the instance's own address.
      assert %{"domain" => d, "web" => web} =
               conn
               |> post("/api/federation/identity-token", %{audience: ctx.domain})
               |> json_response(200)

      assert {d, web} == {ctx.domain, "http://" <> ctx.domain}

      # Its card names a web app elsewhere (as `www.` or another port does): an invite link's
      # host stands for the instance, and connections carry the web app and the name.
      peer = Peers.get(ctx.domain)

      peer
      |> Dissonance.Federation.Peer.changeset(%{
        card: Map.merge(peer.card, %{"web" => "http://www.b.test:5174", "name" => "Casa B"})
      })
      |> Repo.update!()

      assert %{"domain" => ^d, "web" => "http://www.b.test:5174"} =
               conn
               |> post("/api/federation/identity-token", %{audience: "b.test:5174"})
               |> json_response(200)

      assert %{
               "data" => [
                 %{"domain" => ^d, "name" => "Casa B", "web" => "http://www.b.test:5174"}
               ]
             } =
               conn |> get("/api/federation/connections") |> json_response(200)

      # A guest session tells the guest's web where home is.
      assert %{"homeWeb" => "http://www.b.test:5174"} =
               build_conn()
               |> post("/api/federation/guest-session", %{token: token(ctx)})
               |> json_response(200)
    end

    test "ending a person's sessions here tells the instances they connected to", ctx do
      user = local_user()
      {:ok, _, _} = Guests.identity_token(user, ctx.domain)
      Accounts.revoke_access(user)

      assert [%{kind: "guest.revoke", domain: d, body: %{"account" => account}}] = Outbox.list()
      assert {d, account} == {ctx.domain, user.id}
    end
  end
end
