defmodule Dissonance.FederationTest.Peer do
  @moduledoc """
  Another instance, served on 127.0.0.1 for the tests: its card comes from
  `:persistent_term` (`{__MODULE__, :card}`), and what reaches its inbox is checked against
  this instance's key and sent to the test process.
  """
  use Plug.Router

  alias Dissonance.Federation.{Keys, Signature}

  plug :match
  plug :dispatch

  get "/api/federation/instance" do
    case :persistent_term.get({__MODULE__, :card}, nil) do
      nil ->
        send_resp(conn, 404, "")

      card ->
        conn |> put_resp_content_type("application/json") |> send_resp(200, Jason.encode!(card))
    end
  end

  post "/api/federation/v1/inbox" do
    {:ok, body, conn} = Plug.Conn.read_body(conn)
    url = "http://#{conn.host}:#{conn.port}#{conn.request_path}"

    verified =
      with {:ok, parsed} <- Signature.parse(Map.new(conn.req_headers)),
           "a.test" <- parsed.domain,
           :ok <- Signature.verify(parsed, "POST", url, body, Keys.current().public_key) do
        true
      else
        _ -> false
      end

    send(:persistent_term.get({__MODULE__, :test}), {:inbox, Jason.decode!(body), verified})
    status = :persistent_term.get({__MODULE__, :status}, 200)

    conn
    |> put_resp_content_type("application/json")
    |> send_resp(status, Jason.encode!(%{error: "nope"}))
  end
end

defmodule Dissonance.FederationTest do
  @moduledoc """
  The base of federation (docs/federation.md step 2): this instance's key and card, the peers
  and the keys remembered for them, signed requests in both directions, the outbox and the
  inbox, and the team's routes. The other instance is `FederationTest.Peer`, served on
  127.0.0.1, so these tests run with `insecure_http` (plain HTTP, private addresses).
  """
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Federation
  alias Dissonance.Federation.{Inbox, Keys, Outbox, Peers, Signature}
  alias Dissonance.FederationTest.Peer, as: FakePeer

  setup do
    before = Application.get_env(:dissonance, Federation)

    Application.put_env(:dissonance, Federation,
      mode: :allowlist,
      domain: "a.test",
      insecure_http: true
    )

    {:ok, pid} =
      start_supervised({Bandit, plug: FakePeer, scheme: :http, ip: {127, 0, 0, 1}, port: 0})

    {:ok, {_ip, port}} = ThousandIsland.listener_info(pid)
    {public, private} = :crypto.generate_key(:eddsa, :ed25519)

    :persistent_term.put({FakePeer, :test}, self())
    :persistent_term.put({FakePeer, :status}, 200)
    domain = "127.0.0.1:#{port}"
    :persistent_term.put({FakePeer, :card}, card(domain, [{public, nil}]))

    on_exit(fn ->
      Application.put_env(:dissonance, Federation, before)
      :persistent_term.erase({FakePeer, :card})
    end)

    %{domain: domain, public: public, private: private}
  end

  defp card(domain, keys) do
    %{
      protocol: "dissonance-federation",
      versions: [1],
      domain: domain,
      name: "Peer",
      keys:
        Enum.map(keys, fn {public, signed_by} ->
          %{
            id: Keys.key_id(public),
            publicKey: Base.url_encode64(public, padding: false),
            signedBy: signed_by
          }
        end),
      accepts: %{guests: false, friends: false, dm: []},
      software: %{name: "dissonance", version: "test"}
    }
  end

  defp signer(public, private),
    do: {Keys.key_id(public), &:crypto.sign(:eddsa, :none, &1, [private, :ed25519])}

  defp allow(domain), do: {:ok, _} = Peers.add(domain, nil, nil)

  # The card is read at most every 10 seconds: as if it was read two minutes ago.
  defp card_read_long_ago(domain) do
    domain
    |> Peers.get()
    |> Ecto.Changeset.change(
      card_fetched_at:
        DateTime.add(DateTime.utc_now(), -120, :second) |> DateTime.truncate(:second)
    )
    |> Repo.update!()
  end

  defp signed_post(conn, ctx, body, opts \\ []) do
    path = "/api/federation/v1/inbox"
    encoded = Jason.encode!(body)
    url = Keyword.get(opts, :url, "http://a.test" <> path)
    signer = Keyword.get(opts, :signer, signer(ctx.public, ctx.private))

    headers =
      Keyword.get_lazy(opts, :headers, fn ->
        Signature.sign("POST", url, encoded, ctx.domain, signer)
      end)

    headers
    |> Enum.reduce(conn, fn {k, v}, conn -> put_req_header(conn, k, v) end)
    |> put_req_header("content-type", "application/json")
    |> post(path, Keyword.get(opts, :sent_body, encoded))
  end

  defp item(kind \\ "ping"),
    do: %{id: Ecto.UUID.generate(), kind: kind, body: %{}, at: DateTime.utc_now()}

  describe "domains" do
    test "are normalized; ports only in development or on 443/8443" do
      assert Federation.normalize_domain("HTTPS://Chat.Example.COM/") == {:ok, "chat.example.com"}
      assert Federation.normalize_domain("chat.example.com:443") == {:ok, "chat.example.com"}

      assert Federation.normalize_domain("chat.example.com:8443") ==
               {:ok, "chat.example.com:8443"}

      assert Federation.normalize_domain("localhost:4001") == {:ok, "localhost:4001"}

      for bad <- [
            "",
            "a b.com",
            "evil.com/path",
            "user@evil.com",
            "-x.com",
            "evil.com:99999",
            nil
          ] do
        assert Federation.normalize_domain(bad) == :error, inspect(bad)
      end

      Application.put_env(:dissonance, Federation,
        mode: :allowlist,
        domain: "a.test",
        insecure_http: false
      )

      assert Federation.normalize_domain("localhost:4001") == :error
    end
  end

  describe "this instance's key and card" do
    test "one key is made, once, and the card publishes it", %{conn: conn} do
      key = Keys.current()
      assert Keys.current().id == key.id
      assert Keys.key_id(key.public_key) == key.key_id

      card = conn |> get("/api/federation/instance") |> json_response(200)

      assert %{"protocol" => "dissonance-federation", "versions" => [1], "domain" => "a.test"} =
               card

      assert [%{"id" => id, "publicKey" => public, "signedBy" => nil}] = card["keys"]
      assert id == key.key_id
      assert Base.url_decode64!(public, padding: false) == key.public_key
      # The private half is stored encrypted, never as it is.
      refute Repo.reload(key).private_key =~ key.public_key
    end

    test "a new key is signed by the old one, which stays on the card retired" do
      old = Keys.current()
      {:ok, new} = Keys.rotate()

      assert Keys.current().id == new.id
      assert new.signed_by == old.key_id

      assert Keys.valid?(
               Keys.rotation_message("a.test", new.public_key),
               new.signature,
               old.public_key
             )

      assert [%{id: first}, %{id: second, retiredAt: %DateTime{}}] = Keys.published()
      assert {first, second} == {new.key_id, old.key_id}
    end

    test "a key read with an older DATA_ENCRYPTION_KEY is written again with the current one" do
      key = Keys.current()
      before = Application.get_env(:dissonance, :data_encryption, [])
      on_exit(fn -> Application.put_env(:dissonance, :data_encryption, before) end)

      new_key = String.duplicate("n", 64)
      Application.put_env(:dissonance, :data_encryption, key: new_key, old_keys: [])
      {_, sign} = Keys.signer()
      assert Keys.valid?("x", sign.("x"), key.public_key)

      assert {_, true} =
               Dissonance.DataEncryption.read(
                 Repo.reload(key).private_key,
                 "federation instance key"
               )
    end

    test "with federation off, no federation route answers", %{conn: conn} do
      Application.put_env(:dissonance, Federation, mode: :off, domain: "a.test")

      assert conn |> get("/api/federation/instance") |> json_response(404) == %{
               "error" => "not_found"
             }

      assert conn |> post("/api/federation/v1/inbox", %{}) |> json_response(404) == %{
               "error" => "not_found"
             }
    end
  end

  describe "signatures" do
    test "a signed request verifies; any change to method, address, body or time doesn't", ctx do
      body = ~s({"a":1})
      url = "https://a.test/api/federation/v1/inbox"

      headers =
        Map.new(
          Signature.sign(
            "POST",
            url,
            body,
            ctx.domain,
            signer(ctx.public, ctx.private),
            1_000_000
          )
        )

      {:ok, parsed} = Signature.parse(headers)

      assert parsed.domain == ctx.domain
      assert :ok = Signature.verify(parsed, "POST", url, body, ctx.public, 1_000_010)

      assert {:error, :bad_signature} =
               Signature.verify(parsed, "PUT", url, body, ctx.public, 1_000_010)

      assert {:error, :bad_signature} =
               Signature.verify(parsed, "POST", url <> "?x", body, ctx.public, 1_000_010)

      assert {:error, :digest_mismatch} =
               Signature.verify(parsed, "POST", url, ~s({"a":2}), ctx.public, 1_000_010)

      assert {:error, :expired} =
               Signature.verify(parsed, "POST", url, body, ctx.public, 1_000_301)

      assert {:error, :from_the_future} =
               Signature.verify(parsed, "POST", url, body, ctx.public, 999_000)

      {other, _} = :crypto.generate_key(:eddsa, :ed25519)

      assert {:error, :bad_signature} =
               Signature.verify(parsed, "POST", url, body, other, 1_000_010)
    end

    test "other labels, components or parameters are refused, not guessed at", ctx do
      headers =
        Map.new(
          Signature.sign(
            "POST",
            "https://a.test/x",
            "",
            ctx.domain,
            signer(ctx.public, ctx.private)
          )
        )

      input = headers["signature-input"]

      for bad <- [
            String.replace(input, "sig1=", "sig2="),
            String.replace(input, ~s("content-digest"), ""),
            String.replace(input, ~s(alg="ed25519"), ~s(alg="rsa-pss-sha512")),
            input <> ~s(;expires=1)
          ] do
        assert {:error, _} = Signature.parse(%{headers | "signature-input" => bad}), bad
      end

      assert {:error, :missing_signature} = Signature.parse(Map.delete(headers, "content-digest"))
    end
  end

  describe "remembered keys" do
    test "the first contact remembers the card's key; a pinned fingerprint must match", ctx do
      assert {:ok, peer} = Peers.add(ctx.domain, nil, nil)
      assert [%{"id" => id}] = peer.keys
      assert id == Keys.key_id(ctx.public)
      assert peer.card["name"] == "Peer"

      Peers.delete(peer)
      {:ok, peer} = Peers.add(ctx.domain, String.upcase(Keys.fingerprint(ctx.public)), nil)
      assert [_] = peer.keys

      Peers.delete(peer)
      {other, _} = :crypto.generate_key(:eddsa, :ed25519)
      {:ok, peer} = Peers.add(ctx.domain, Keys.fingerprint(other), nil)
      assert peer.keys == []
      assert peer.last_error == "fingerprint_mismatch"
    end

    test "with a pin, only the pinned key is remembered, not others on the same card", ctx do
      {other, _} = :crypto.generate_key(:eddsa, :ed25519)
      :persistent_term.put({FakePeer, :card}, card(ctx.domain, [{other, nil}, {ctx.public, nil}]))

      {:ok, peer} = Peers.add(ctx.domain, Keys.fingerprint(ctx.public), nil)
      assert [%{"id" => id}] = peer.keys
      assert id == Keys.key_id(ctx.public)
    end

    test "pinning a peer already known: keys that don't match the pin are forgotten", ctx do
      {other, _} = :crypto.generate_key(:eddsa, :ed25519)
      :persistent_term.put({FakePeer, :card}, card(ctx.domain, [{other, nil}]))
      allow(ctx.domain)
      assert [_] = Peers.get(ctx.domain).keys

      {:ok, peer} = Peers.add(ctx.domain, Keys.fingerprint(ctx.public), nil)
      assert peer.keys == []
      assert peer.last_error == "fingerprint_mismatch"
      assert Peers.remembered_key(ctx.domain, Keys.key_id(other)) == nil
    end

    test "a new key signed by a remembered one is accepted, even through a chain", ctx do
      allow(ctx.domain)
      {k2, p2} = :crypto.generate_key(:eddsa, :ed25519)
      {k3, _} = :crypto.generate_key(:eddsa, :ed25519)

      sig2 =
        :crypto.sign(:eddsa, :none, Keys.rotation_message(ctx.domain, k2), [ctx.private, :ed25519])

      sig3 = :crypto.sign(:eddsa, :none, Keys.rotation_message(ctx.domain, k3), [p2, :ed25519])

      by = fn public, sig ->
        %{key: Keys.key_id(public), signature: Base.url_encode64(sig, padding: false)}
      end

      # Newest first, as a card lists them: k3 (signed by k2), k2 (signed by k1), k1.
      :persistent_term.put(
        {FakePeer, :card},
        card(ctx.domain, [{k3, by.(k2, sig3)}, {k2, by.(ctx.public, sig2)}, {ctx.public, nil}])
      )

      card_read_long_ago(ctx.domain)

      assert {:ok, ^k3} = Peers.public_key(ctx.domain, Keys.key_id(k3))
      assert Peers.get(ctx.domain).status == "allowed"
    end

    test "cards older than an hour are read again", ctx do
      allow(ctx.domain)

      :persistent_term.put(
        {FakePeer, :card},
        Map.put(card(ctx.domain, [{ctx.public, nil}]), :name, "Renamed")
      )

      Peers.refresh_stale()
      assert Peers.get(ctx.domain).card["name"] == "Peer"

      Peers.refresh_stale(DateTime.add(DateTime.utc_now(), 2 * 3600))
      assert Peers.get(ctx.domain).card["name"] == "Renamed"
    end

    test "a key that changes without a signature pauses the peer until the team trusts it", ctx do
      allow(ctx.domain)
      {other, _} = :crypto.generate_key(:eddsa, :ed25519)
      :persistent_term.put({FakePeer, :card}, card(ctx.domain, [{other, nil}]))
      # Right after the last read, an unknown key is just unknown.
      assert {:error, :unknown_key} = Peers.public_key(ctx.domain, Keys.key_id(other))
      card_read_long_ago(ctx.domain)

      assert {:error, :key_changed} = Peers.public_key(ctx.domain, Keys.key_id(other))
      peer = Peers.get(ctx.domain)
      assert {peer.status, peer.paused_reason} == {"paused", "key_changed"}
      refute Peers.allowed?(ctx.domain)

      assert {:ok, peer} = Peers.trust_new_key(peer)
      assert peer.status == "allowed"
      assert {:ok, ^other} = Peers.public_key(ctx.domain, Keys.key_id(other))
    end
  end

  describe "the inbox" do
    test "a signed item from an allowed peer is received once", %{conn: conn} = ctx do
      allow(ctx.domain)
      item = item()

      assert %{"ok" => true, "duplicate" => false} =
               conn |> signed_post(ctx, item) |> json_response(200)

      # Delivered again (the sender didn't hear the answer): accepted, and nothing happens twice.
      assert %{"ok" => true, "duplicate" => true} =
               build_conn() |> signed_post(ctx, item) |> json_response(200)

      assert Peers.get(ctx.domain).last_seen_at
    end

    test "the same signed request sent twice is refused the second time", %{conn: conn} = ctx do
      allow(ctx.domain)
      encoded = Jason.encode!(item())

      headers =
        Signature.sign(
          "POST",
          "http://a.test/api/federation/v1/inbox",
          encoded,
          ctx.domain,
          signer(ctx.public, ctx.private)
        )

      assert conn
             |> signed_post(ctx, nil, headers: headers, sent_body: encoded)
             |> json_response(200)

      assert build_conn()
             |> signed_post(ctx, nil, headers: headers, sent_body: encoded)
             |> json_response(401) == %{"error" => "replayed"}
    end

    test "a changed body, another address or an unknown key is refused", %{conn: conn} = ctx do
      allow(ctx.domain)
      encoded = Jason.encode!(item())

      headers =
        Signature.sign(
          "POST",
          "http://a.test/api/federation/v1/inbox",
          encoded,
          ctx.domain,
          signer(ctx.public, ctx.private)
        )

      tampered = Jason.encode!(item())

      assert conn
             |> signed_post(ctx, nil, headers: headers, sent_body: tampered)
             |> json_response(401) == %{"error" => "digest_mismatch"}

      assert build_conn()
             |> signed_post(ctx, item(), url: "http://b.test/api/federation/v1/inbox")
             |> json_response(401) == %{"error" => "bad_signature"}

      {other, other_private} = :crypto.generate_key(:eddsa, :ed25519)

      assert build_conn()
             |> signed_post(ctx, item(), signer: signer(other, other_private))
             |> json_response(401) == %{"error" => "unknown_key"}
    end

    test "an instance the team didn't add, or blocked, is refused", %{conn: conn} = ctx do
      assert conn |> signed_post(ctx, item()) |> json_response(403) == %{"error" => "not_allowed"}

      allow(ctx.domain)
      {:ok, _} = Peers.set_status(Peers.get(ctx.domain), "blocked")

      assert build_conn() |> signed_post(ctx, item()) |> json_response(403) == %{
               "error" => "not_allowed"
             }
    end

    test "requests signed by someone else in a peer's name don't use up its limit",
         %{conn: conn} = ctx do
      allow(ctx.domain)
      before = Application.get_env(:dissonance, Dissonance.RateLimit, [])
      Application.put_env(:dissonance, Dissonance.RateLimit, federation_request: {2, 60_000})
      on_exit(fn -> Application.put_env(:dissonance, Dissonance.RateLimit, before) end)

      # The peer's key id, someone else's private key.
      {_, forger} = :crypto.generate_key(:eddsa, :ed25519)
      forged = {Keys.key_id(ctx.public), &:crypto.sign(:eddsa, :none, &1, [forger, :ed25519])}

      for _ <- 1..5 do
        assert build_conn() |> signed_post(ctx, item(), signer: forged) |> json_response(401) ==
                 %{"error" => "bad_signature"}
      end

      assert conn |> signed_post(ctx, item()) |> json_response(200)
      assert build_conn() |> signed_post(ctx, item()) |> json_response(200)
      assert build_conn() |> signed_post(ctx, item()) |> json_response(429)
    end

    test "why a key couldn't be had is not told to the caller", %{conn: conn} = ctx do
      allow(ctx.domain)
      :persistent_term.erase({FakePeer, :card})
      card_read_long_ago(ctx.domain)
      {other, other_private} = :crypto.generate_key(:eddsa, :ed25519)

      assert conn
             |> signed_post(ctx, item(), signer: signer(other, other_private))
             |> json_response(401) == %{"error" => "unknown_key"}

      # The team still sees it.
      assert Peers.get(ctx.domain).last_error == "not_federating"
    end

    test "in open mode any instance is accepted, and remembered", %{conn: conn} = ctx do
      Application.put_env(:dissonance, Federation,
        mode: :open,
        domain: "a.test",
        insecure_http: true
      )

      assert conn |> signed_post(ctx, item()) |> json_response(200)
      assert %{status: "seen", keys: [_]} = Peers.get(ctx.domain)
    end

    test "an unknown kind or a malformed item is refused", %{conn: conn} = ctx do
      allow(ctx.domain)

      assert conn |> signed_post(ctx, item("nope")) |> json_response(422) == %{
               "error" => "unknown_kind"
             }

      assert build_conn() |> signed_post(ctx, %{id: "x", kind: "ping"}) |> json_response(422) ==
               %{"error" => "invalid"}
    end

    test "old nonces and received ids are forgotten" do
      Inbox.claim_nonce("b.test", "n" <> String.duplicate("x", 20))
      assert :ok = Inbox.prune(DateTime.add(DateTime.utc_now(), 9 * 86_400))
      assert :ok = Inbox.claim_nonce("b.test", "n" <> String.duplicate("x", 20))
    end
  end

  describe "the routes of conversations across instances" do
    # Through the router, signed, as another instance calls them: each answers (a refusal
    # here, nothing being shared), none breaks. A controller action named like a function of
    # the controller itself (`call/2`) once took over every one of them.
    test "each signed route answers", %{conn: conn} = ctx do
      allow(ctx.domain)
      id = Ecto.UUID.generate()

      for {method, path, body} <- [
            {"POST", "/api/federation/v1/dm", %{}},
            {"POST", "/api/federation/v1/dm/#{id}/typing", %{person: %{}, typing: true}},
            {"POST", "/api/federation/v1/dm/#{id}/call", %{as: id, action: "start"}},
            {"GET", "/api/federation/v1/dm/#{id}/call", nil},
            {"POST", "/api/federation/v1/dm/#{id}/call-state", %{call: %{}}},
            {"POST", "/api/federation/v1/dm/#{id}/group", %{as: id, action: "rename"}},
            {"GET", "/api/federation/v1/dm/#{id}/events", nil},
            {"POST", "/api/federation/v1/notify", %{person: id}},
            {"POST", "/api/federation/v1/reports", %{report: id, person: id}}
          ] do
        encoded = body && Jason.encode!(body)
        url = "http://a.test" <> path

        conn =
          Signature.sign(method, url, encoded, ctx.domain, signer(ctx.public, ctx.private))
          |> Enum.reduce(build_conn(), fn {k, v}, conn -> put_req_header(conn, k, v) end)
          |> put_req_header("content-type", "application/json")
          |> dispatch(@endpoint, method, path, encoded || "")

        assert conn.status in [404, 422], "#{method} #{path}: #{conn.status}"
      end

      _ = conn
    end
  end

  describe "the outbox" do
    test "delivers signed, in order, and forgets what was delivered", ctx do
      allow(ctx.domain)
      {:ok, first} = Outbox.enqueue(ctx.domain, "ping", %{"n" => 1})
      {:ok, second} = Outbox.enqueue(ctx.domain, "ping", %{"n" => 2})

      assert Outbox.deliver_due() == 1
      assert_receive {:inbox, %{"id" => id, "kind" => "ping", "body" => %{"n" => 1}}, true}
      assert id == first.id

      assert Outbox.deliver_due() == 1
      assert_receive {:inbox, %{"id" => id2, "body" => %{"n" => 2}}, true}
      assert id2 == second.id
      assert Outbox.list() == []
    end

    test "waits longer after each failure, and the next item waits behind it", ctx do
      allow(ctx.domain)
      :persistent_term.put({FakePeer, :status}, 503)
      {:ok, _} = Outbox.enqueue(ctx.domain, "ping", %{"n" => 1})
      {:ok, _} = Outbox.enqueue(ctx.domain, "ping", %{"n" => 2})

      assert Outbox.deliver_due() == 0
      assert_receive {:inbox, %{"body" => %{"n" => 1}}, true}
      [_second, first] = Outbox.list()
      assert {first.attempts, first.last_error} == {1, "http_503"}
      assert DateTime.diff(first.next_attempt_at, DateTime.utc_now()) in 8..10

      # Not due yet: nothing is sent, not even the second item.
      assert Outbox.deliver_due() == 0
      refute_receive {:inbox, _, _}

      :persistent_term.put({FakePeer, :status}, 200)
      later = DateTime.add(DateTime.utc_now(), 11)
      assert Outbox.deliver_due(later) == 1
      assert_receive {:inbox, %{"body" => %{"n" => 1}}, true}
    end

    test "an item the peer refuses is kept as rejected; one too old expires", ctx do
      allow(ctx.domain)
      :persistent_term.put({FakePeer, :status}, 422)
      {:ok, _} = Outbox.enqueue(ctx.domain, "ping", %{})
      Outbox.deliver_due()
      assert [%{status: "rejected", last_error: "nope"}] = Outbox.list()

      {:ok, old} = Outbox.enqueue(ctx.domain, "ping", %{})
      Outbox.deliver_due(DateTime.add(DateTime.utc_now(), 8 * 86_400))
      assert Repo.reload(old).status == "expired"
      assert Peers.get(ctx.domain).unreachable_since
    end

    test "a peer that doesn't take this instance yet (401, 403, 404) is tried again later", ctx do
      allow(ctx.domain)

      for status <- [401, 403, 404] do
        :persistent_term.put({FakePeer, :status}, status)
        {:ok, item} = Outbox.enqueue(ctx.domain, "ping", %{})
        Outbox.deliver_due()
        assert %{status: "pending", attempts: 1} = Repo.reload(item)
        Repo.delete!(item)
      end
    end

    test "peers waiting out a long retry don't crowd out one whose time has come", ctx do
      allow(ctx.domain)
      later = DateTime.add(DateTime.utc_now(), 3600)

      for n <- 1..60 do
        {:ok, stuck} = Outbox.enqueue("stuck#{n}.test", "ping", %{})
        stuck |> Ecto.Changeset.change(next_attempt_at: later) |> Repo.update!()
      end

      {:ok, _} = Outbox.enqueue(ctx.domain, "ping", %{"n" => 1})
      assert Outbox.deliver_due() == 1
      assert_receive {:inbox, %{"body" => %{"n" => 1}}, true}
    end

    test "nothing goes to an instance this one doesn't talk to", ctx do
      {:ok, _} = Outbox.enqueue(ctx.domain, "ping", %{})
      assert Outbox.deliver_due() == 0
      refute_receive {:inbox, _, _}
      assert [%{status: "pending", last_error: "not_allowed"}] = Outbox.list()
    end
  end

  describe "the team's routes" do
    defp user(role) do
      n = System.unique_integer([:positive])

      %User{}
      |> User.changeset(%{
        email: "f_#{n}@example.com",
        google_sub: "f_sub_#{n}",
        display_name: "F#{n}",
        role: role
      })
      |> Repo.insert!()
      |> Dissonance.TeamFixtures.team_ready()
    end

    defp as(conn, user) do
      {:ok, {token, _}} = Accounts.create_session(user)
      init_test_session(conn, %{token: token})
    end

    test "an admin sees the key, adds, blocks and removes a peer, and rotates the key",
         %{conn: conn} = ctx do
      admin = user("admin")

      shown = conn |> as(admin) |> get("/api/admin/federation") |> json_response(200)

      assert %{
               "mode" => "allowlist",
               "domain" => "a.test",
               "key" => %{"fingerprint" => fp},
               "peers" => []
             } = shown

      assert fp == Keys.fingerprint(Keys.current().public_key)

      added =
        conn
        |> as(admin)
        |> post("/api/admin/federation/peers", %{domain: ctx.domain})
        |> json_response(201)

      assert %{"peer" => %{"status" => "allowed", "fingerprints" => [_], "name" => "Peer"}} =
               added

      blocked =
        conn
        |> as(admin)
        |> patch("/api/admin/federation/peers/#{ctx.domain}", %{status: "blocked"})
        |> json_response(200)

      assert blocked["peer"]["status"] == "blocked"

      assert conn
             |> as(admin)
             |> delete("/api/admin/federation/peers/#{ctx.domain}")
             |> response(204)

      assert %{"key" => %{"id" => _}} =
               conn |> as(admin) |> post("/api/admin/federation/key/rotate") |> json_response(200)

      actions = Repo.all(Dissonance.Accounts.AdminLog) |> Enum.map(& &1.action)

      assert Enum.sort(actions) ==
               Enum.sort(
                 ~w(federation.peer_add federation.peer_blocked federation.peer_remove federation.key_rotate)
               )
    end

    test "pinging a peer sends a signed request now and shows the answer", %{conn: conn} = ctx do
      admin = user("admin")
      allow(ctx.domain)

      assert %{"ok" => true, "status" => 200} =
               conn
               |> as(admin)
               |> post("/api/admin/federation/peers/#{ctx.domain}/ping")
               |> json_response(200)

      assert_receive {:inbox, %{"kind" => "ping"}, true}

      :persistent_term.put({FakePeer, :status}, 403)

      assert %{"ok" => false, "status" => 403, "error" => "nope"} =
               conn
               |> as(admin)
               |> post("/api/admin/federation/peers/#{ctx.domain}/ping")
               |> json_response(200)

      assert conn
             |> as(admin)
             |> post("/api/admin/federation/peers/nowhere.test/ping")
             |> json_response(404)
    end

    test "a bad domain, this instance, or federation off are refused", %{conn: conn} do
      admin = user("admin")

      assert conn
             |> as(admin)
             |> post("/api/admin/federation/peers", %{domain: "not a domain"})
             |> json_response(422)

      assert conn
             |> as(admin)
             |> post("/api/admin/federation/peers", %{domain: "a.test"})
             |> json_response(422) == %{"error" => "self"}

      Application.put_env(:dissonance, Federation, mode: :off, domain: "a.test")

      assert %{"mode" => "off", "key" => nil} =
               conn |> as(admin) |> get("/api/admin/federation") |> json_response(200)

      assert conn
             |> as(admin)
             |> post("/api/admin/federation/peers", %{domain: "b.test"})
             |> json_response(409)
    end

    test "staff and members can't", %{conn: conn} do
      for role <- ["staff", "member"] do
        assert conn |> as(user(role)) |> get("/api/admin/federation") |> json_response(403)
      end
    end
  end
end
