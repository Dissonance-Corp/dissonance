defmodule Dissonance.FederationPresenceTest.Peer do
  @moduledoc "The other instance: it answers its card and tells the test what it was sent."
  use Plug.Router

  plug Plug.Parsers, parsers: [:json], json_decoder: Jason
  plug :match
  plug :dispatch

  get "/api/federation/instance" do
    conn
    |> put_resp_content_type("application/json")
    |> send_resp(200, Jason.encode!(:persistent_term.get({__MODULE__, :card})))
  end

  post "/api/federation/v1/presence" do
    send(:persistent_term.get({__MODULE__, :test}), {:peer, :presence, conn.body_params})
    send_resp(conn, 204, "")
  end
end

defmodule Dissonance.FederationPresenceTest do
  @moduledoc """
  Status between friends on different instances (docs/federation.md section 10). This
  instance is `a.test`; `Peer` is the other one.
  """
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Federation
  alias Dissonance.Accounts.User
  alias Dissonance.Federation.{Cards, Keys, Peers}
  alias Dissonance.Federation.Presence, as: FedPresence
  alias Dissonance.Friendships.Friendship
  alias Dissonance.FederationPresenceTest.Peer
  alias DissonanceWeb.Presence

  @bruno "6f1c0d7e-8a52-4a8e-9d6f-0e3b3c2f1a10"

  setup do
    before = Application.get_env(:dissonance, Federation)

    Application.put_env(:dissonance, Federation,
      mode: :allowlist,
      domain: "a.test",
      insecure_http: true
    )

    Application.put_env(:dissonance, :federation_presence_flush_ms, 20)

    on_exit(fn ->
      Application.put_env(:dissonance, Federation, before)
      Application.delete_env(:dissonance, :federation_presence_flush_ms)
      FedPresence.reset()
    end)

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

    :persistent_term.put({Peer, :test}, self())
    {:ok, _} = Peers.add(domain, nil, nil)

    ana = local("ana")

    {:ok, bruno} =
      Cards.upsert(domain, %{"id" => @bruno, "username" => "bruno", "displayName" => "Bruno"})

    friends!(ana, bruno)
    %{domain: domain, ana: ana, bruno: bruno}
  end

  defp local(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@example.com",
      google_sub: "#{name}_#{n}",
      display_name: name
    })
    |> Ecto.Changeset.put_change(:username, "#{name}#{n}")
    |> Repo.insert!()
  end

  defp friends!(a, b),
    do: Repo.insert!(%Friendship{requester_id: a.id, addressee_id: b.id, status: "accepted"})

  defp online!(user, meta) do
    {:ok, _} =
      Presence.track(
        self(),
        "presence:global",
        user.id,
        Map.merge(%{user_id: user.id, conn_id: "t"}, meta)
      )
  end

  # The whole list the peer gets next (changes may arrive in between).
  defp full_list do
    FedPresence.send_full()
    assert_receive {:peer, :presence, %{"full" => true, "people" => people}}
    people
  end

  test "a status goes only where they have friends, while they show it there", ctx do
    online!(ctx.ana, %{status: "dnd", game: %{game: "Xadrez", since: 100}})
    carla = local("carla")
    online!(carla, %{status: "online"})

    assert [%{"id" => id, "status" => "dnd", "game" => %{"name" => "Xadrez", "since" => 100}}] =
             full_list()

    assert id == ctx.ana.id

    # Turned off: the peer hears at once that they are offline, and no list has them.
    {:ok, {token, _}} = Dissonance.Accounts.create_session(ctx.ana)

    build_conn()
    |> put_req_header("authorization", "Bearer " <> token)
    |> patch("/api/me", %{federatedPresence: false})
    |> json_response(200)

    # Gathered for a moment with other changes (a timer an earlier test started, too).
    assert_receive {:peer, :presence, %{"full" => false, "people" => [%{"status" => "offline"}]}},
                   3_000

    assert full_list() == []
  end

  test "someone invisible is offline elsewhere too", ctx do
    online!(ctx.ana, %{status: "invisible"})
    assert full_list() == []
  end

  test "what their instance says shows as their card's status, for its friends' cards only",
       ctx do
    say = fn people, full ->
      FedPresence.receive_status(ctx.domain, %{"people" => people, "full" => full})
    end

    assert :ok = say.([%{"id" => @bruno, "status" => "away", "game" => %{"name" => "Go"}}], false)
    assert Presence.get_user_presence(ctx.bruno.id).status == "away"

    assert %{metas: [%{remote: true, game: %{game: "Go"}}]} =
             Presence.get_by_key("presence:global", ctx.bruno.id)

    # Someone of theirs nobody here is friends with: nothing.
    {:ok, dani} = Cards.upsert(ctx.domain, %{"id" => Ecto.UUID.generate(), "username" => "dani"})
    :ok = say.([%{"id" => dani.home_user_id, "status" => "online"}], false)
    refute Presence.online?(dani.id)

    # A whole list without bruno: offline.
    :ok = say.([], true)
    refute Presence.online?(ctx.bruno.id)

    # An instance gone quiet: its people go offline.
    :ok = say.([%{"id" => @bruno, "status" => "online"}], false)
    assert Presence.online?(ctx.bruno.id)
    FedPresence.forget_quiet(0)
    refute Presence.online?(ctx.bruno.id)

    # Not from an instance this one doesn't talk to.
    assert {:error, :not_allowed} =
             FedPresence.receive_status("elsewhere.test", %{"people" => [], "full" => true})
  end
end
