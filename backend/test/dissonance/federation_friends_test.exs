defmodule Dissonance.FederationFriendsTest.Peer do
  @moduledoc "Another instance, on 127.0.0.1: its card, and one person, `bruno`."
  use Plug.Router

  plug :match
  plug :dispatch

  get "/api/federation/instance" do
    conn
    |> put_resp_content_type("application/json")
    |> send_resp(200, Jason.encode!(:persistent_term.get({__MODULE__, :card})))
  end

  get "/api/federation/v1/users/:username" do
    case username do
      "bruno" ->
        person = %{id: "bruno-id", username: "bruno", displayName: "Bruno"}
        conn |> put_resp_content_type("application/json") |> send_resp(200, Jason.encode!(person))

      _ ->
        conn
        |> put_resp_content_type("application/json")
        |> send_resp(404, ~s({"error":"not_found"}))
    end
  end
end

defmodule Dissonance.FederationFriendsTest do
  @moduledoc """
  Friends across instances (docs/federation.md section 8). This instance is `a.test`; the
  other one is `FederationFriendsTest.Peer`, whose `bruno` can be found, and whose deliveries
  are handed to the inbox directly.
  """
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.{Accounts, DirectMessaging, Federation, Friendships}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation.{Cards, Friends, Inbox, Keys, Outbox, Peers}
  alias Dissonance.FederationFriendsTest.Peer

  setup do
    before = Application.get_env(:dissonance, Federation)

    Application.put_env(:dissonance, Federation,
      mode: :allowlist,
      domain: "a.test",
      insecure_http: true
    )

    on_exit(fn -> Application.put_env(:dissonance, Federation, before) end)

    {:ok, pid} =
      start_supervised({Bandit, plug: Peer, scheme: :http, ip: {127, 0, 0, 1}, port: 0})

    {:ok, {_ip, port}} = ThousandIsland.listener_info(pid)
    domain = "127.0.0.1:#{port}"
    {public, _} = :crypto.generate_key(:eddsa, :ed25519)

    :persistent_term.put({Peer, :card}, %{
      protocol: "dissonance-federation",
      versions: [1],
      domain: domain,
      keys: [%{id: Keys.key_id(public), publicKey: Base.url_encode64(public, padding: false)}]
    })

    {:ok, _} = Peers.add(domain, nil, nil)
    %{domain: domain, ana: local("ana")}
  end

  defp local(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@example.com",
      google_sub: "#{name}_#{n}",
      display_name: String.capitalize(name)
    })
    |> Ecto.Changeset.put_change(:username, "#{name}#{n}")
    |> Repo.insert!()
  end

  defp deliver(domain, kind, body),
    do:
      Inbox.receive_item(domain, %{"id" => Ecto.UUID.generate(), "kind" => kind, "body" => body})

  defp from_bruno, do: %{"id" => "bruno-id", "username" => "bruno", "displayName" => "Bruno"}

  test "an address of an instance this one talks to is a person there; any other is an e-mail",
       ctx do
    assert Friends.address("bruno@" <> ctx.domain) == {"bruno", ctx.domain}
    assert Friends.address("@Bruno@" <> String.upcase(ctx.domain)) == {"bruno", ctx.domain}
    assert Friends.address("bruno@gmail.com") == nil
    assert Friends.address("bruno@a.test") == nil

    Application.put_env(:dissonance, Federation, mode: :off, domain: "a.test")
    assert Friends.address("bruno@" <> ctx.domain) == nil
  end

  test "asking someone there: their card here, a pending request, and the request on its way",
       ctx do
    assert {:ok, f} = Friendships.send_request(ctx.ana, "bruno@" <> ctx.domain)
    assert f.status == "pending"

    card = Repo.get!(User, f.addressee_id)

    assert {card.username, card.home_domain, card.home_user_id} ==
             {"bruno@" <> ctx.domain, ctx.domain, "bruno-id"}

    assert [%{kind: "friend.request", body: %{"to" => "bruno-id", "from" => from}}] =
             Outbox.list()

    assert from["id"] == ctx.ana.id

    assert {:error, :user_not_found} = Friendships.send_request(ctx.ana, "nobody@" <> ctx.domain)
  end

  test "a request from there arrives as an incoming one; accepting tells them", ctx do
    assert :ok =
             deliver(ctx.domain, "friend.request", %{"from" => from_bruno(), "to" => ctx.ana.id})

    %{incoming: [request]} = Friendships.list_pending_requests(ctx.ana)
    assert request.user.username == "bruno@" <> ctx.domain

    {:ok, f} = Friendships.accept_request(ctx.ana, request.id)
    Friends.accepted(f)
    assert [%{kind: "friend.accept", body: %{"to" => "bruno-id"}}] = Outbox.list()
  end

  test "their accept makes friends here; their removal ends it", ctx do
    {:ok, f} = Friendships.send_request(ctx.ana, "bruno@" <> ctx.domain)

    assert :ok =
             deliver(ctx.domain, "friend.accept", %{"from" => from_bruno(), "to" => ctx.ana.id})

    assert Friendships.friends?(ctx.ana.id, f.addressee_id)

    assert :ok =
             deliver(ctx.domain, "friend.remove", %{"from" => from_bruno(), "to" => ctx.ana.id})

    refute Friendships.get_friendship(ctx.ana.id, f.addressee_id)
  end

  test "they can't accept their own request for the person here", ctx do
    assert :ok =
             deliver(ctx.domain, "friend.request", %{"from" => from_bruno(), "to" => ctx.ana.id})

    assert :ok =
             deliver(ctx.domain, "friend.accept", %{"from" => from_bruno(), "to" => ctx.ana.id})

    card = Cards.get(ctx.domain, "bruno-id")
    refute Friendships.friends?(ctx.ana.id, card.id)
    assert %{incoming: [_]} = Friendships.list_pending_requests(ctx.ana)
  end

  test "requests to one person from one instance are limited before any card is made", ctx do
    for n <- 1..8 do
      person = %{"id" => "p#{n}", "username" => "p_#{n}", "displayName" => "P"}
      assert :ok = deliver(ctx.domain, "friend.request", %{"from" => person, "to" => ctx.ana.id})
    end

    assert %{incoming: incoming} = Friendships.list_pending_requests(ctx.ana)
    assert length(incoming) == 5
    refute Cards.get(ctx.domain, "p8")
  end

  test "someone who turned requests from other instances off: not found, nothing arrives", ctx do
    {:ok, ana} = ctx.ana |> Ecto.Changeset.change(federated_requests: false) |> Repo.update()
    assert Friends.lookup_local(ana.username) == nil

    assert :ok = deliver(ctx.domain, "friend.request", %{"from" => from_bruno(), "to" => ana.id})
    assert %{incoming: []} = Friendships.list_pending_requests(ana)
  end

  test "a block keeps their requests out, and says nothing", ctx do
    {:ok, card} = Cards.upsert(ctx.domain, from_bruno())
    {:ok, _} = Dissonance.Blocks.block(ctx.ana, card.id)

    assert :ok =
             deliver(ctx.domain, "friend.request", %{"from" => from_bruno(), "to" => ctx.ana.id})

    assert %{incoming: []} = Friendships.list_pending_requests(ctx.ana)
    assert Outbox.list() == []
  end

  test "looking up: this instance's own people only, by exact username", ctx do
    assert %{"id" => id, "username" => username} = Friends.lookup_local(ctx.ana.username)
    assert {id, username} == {ctx.ana.id, ctx.ana.username}
    assert Friends.lookup_local("nobody") == nil

    {:ok, card} = Cards.upsert(ctx.domain, from_bruno())
    assert Friends.lookup_local(card.username) == nil
  end

  test "the apps see whether federation is on, and the person's setting, and can change it",
       ctx do
    {:ok, {token, _}} = Accounts.create_session(ctx.ana)
    conn = build_conn() |> put_req_header("authorization", "Bearer " <> token)

    assert %{"federation" => true, "federatedRequests" => true} =
             conn |> get("/api/me") |> json_response(200) |> Map.fetch!("data")

    conn |> patch("/api/me", %{federatedRequests: false}) |> json_response(200)
    assert Repo.get!(User, ctx.ana.id).federated_requests == false

    Application.put_env(:dissonance, Federation, mode: :off, domain: "a.test")

    assert %{"federation" => false} =
             conn |> get("/api/me") |> json_response(200) |> Map.fetch!("data")
  end

  # Their instance has to mirror it at once (Dissonance.Federation.Direct); this one doesn't.
  test "a DM with a friend whose instance does not open it is refused, nothing created", ctx do
    {:ok, f} = Friendships.send_request(ctx.ana, "bruno@" <> ctx.domain)
    deliver(ctx.domain, "friend.accept", %{"from" => from_bruno(), "to" => ctx.ana.id})

    assert {:error, :remote} = DirectMessaging.open_conversation(ctx.ana.id, f.addressee_id)

    {:ok, {token, _}} = Accounts.create_session(ctx.ana)

    assert build_conn()
           |> put_req_header("authorization", "Bearer " <> token)
           |> post("/api/dm", %{userId: f.addressee_id})
           |> json_response(422) ==
             %{"error" => "remote"}
  end
end
