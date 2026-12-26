defmodule DissonanceWeb.FederationOriginsTest.Home do
  @moduledoc "Another instance, on 127.0.0.1: its card names its web app's origin."
  use Plug.Router

  plug :match
  plug :dispatch

  get "/api/federation/instance" do
    conn
    |> put_resp_content_type("application/json")
    |> send_resp(200, Jason.encode!(:persistent_term.get({__MODULE__, :card})))
  end
end

defmodule DissonanceWeb.FederationOriginsTest do
  @moduledoc """
  Another instance's web app calling this one (docs/federation.md 7.4): its pages may, with a
  guest session's token only; this instance's cookie never signs them in; the guest socket takes
  a guest's token and nothing else. And messages say where a guest author comes from.
  """
  use DissonanceWeb.ConnCase, async: false

  require Phoenix.ChannelTest

  alias Dissonance.{Accounts, Federation}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation.{Keys, Peers}
  alias DissonanceWeb.FederationOriginsTest.Home

  @endpoint DissonanceWeb.Endpoint
  @peer_web "http://peer.test:5173"

  setup do
    before = Application.get_env(:dissonance, Federation)

    Application.put_env(:dissonance, Federation,
      mode: :allowlist,
      domain: "a.test",
      insecure_http: true
    )

    Peers.forget_web_origins()

    on_exit(fn ->
      Application.put_env(:dissonance, Federation, before)
      Peers.forget_web_origins()
    end)

    {:ok, pid} =
      start_supervised({Bandit, plug: Home, scheme: :http, ip: {127, 0, 0, 1}, port: 0})

    {:ok, {_ip, port}} = ThousandIsland.listener_info(pid)
    domain = "127.0.0.1:#{port}"
    {public, _private} = :crypto.generate_key(:eddsa, :ed25519)

    :persistent_term.put({Home, :card}, %{
      protocol: "dissonance-federation",
      versions: [1],
      domain: domain,
      web: @peer_web,
      keys: [%{id: Keys.key_id(public), publicKey: Base.url_encode64(public, padding: false)}]
    })

    {:ok, _} = Peers.add(domain, nil, nil)
    %{domain: domain}
  end

  defp local_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "o_#{n}@example.com",
      google_sub: "o_sub_#{n}",
      display_name: "O#{n}"
    })
    |> Repo.insert!()
  end

  defp guest(domain) do
    %User{}
    |> Ecto.Changeset.change(
      home_domain: domain,
      home_user_id: "acc-1",
      username: "ana@" <> domain,
      display_name: "Ana"
    )
    |> Repo.insert!()
  end

  defp session(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    token
  end

  test "the card names this instance's web app; the peers' web apps are known from theirs" do
    assert Federation.card().web == "http://localhost:5173"
    assert Peers.web_origins() == [@peer_web]
  end

  test "a peer's web app passes CORS", %{conn: conn} do
    conn =
      conn
      |> put_req_header("origin", @peer_web)
      |> put_req_header("access-control-request-method", "GET")
      |> options("/api/me")

    assert get_resp_header(conn, "access-control-allow-origin") == [@peer_web]

    other =
      build_conn()
      |> put_req_header("origin", "https://evil.test")
      |> put_req_header("access-control-request-method", "GET")
      |> options("/api/me")

    assert get_resp_header(other, "access-control-allow-origin") != ["https://evil.test"]
  end

  test "this instance's cookie never signs in a page of another site", %{conn: conn} do
    token = session(local_user())
    assert conn |> init_test_session(%{token: token}) |> get("/api/me") |> json_response(200)

    assert build_conn()
           |> init_test_session(%{token: token})
           |> put_req_header("origin", @peer_web)
           |> get("/api/me")
           |> json_response(401)
  end

  test "a peer's page writes only with a token in Authorization", %{domain: domain} do
    assert build_conn()
           |> put_req_header("origin", @peer_web)
           |> patch("/api/me", %{status: "dnd"})
           |> response(403)

    # Only a guest session's: not any header, nor one of this instance's own people.
    for header <- ["Bearer nonsense", "Basic eDp5", "Bearer " <> session(local_user())] do
      assert build_conn()
             |> put_req_header("origin", @peer_web)
             |> put_req_header("authorization", header)
             |> post("/auth/password/login", %{username: "x", password: "y"})
             |> response(403)
    end

    token = session(guest(domain))

    assert build_conn()
           |> put_req_header("origin", @peer_web)
           |> put_req_header("authorization", "Bearer " <> token)
           |> patch("/api/me", %{status: "dnd"})
           |> json_response(200)

    # Another site, token or not, is still refused.
    assert build_conn()
           |> put_req_header("origin", "https://evil.test")
           |> put_req_header("authorization", "Bearer " <> token)
           |> patch("/api/me", %{status: "dnd"})
           |> response(403)
  end

  test "the guest socket: peers' pages may open it, with a guest's token only", %{domain: domain} do
    assert DissonanceWeb.OriginCheck.socket_origin?(URI.parse(@peer_web))
    refute DissonanceWeb.OriginCheck.socket_origin?(URI.parse("https://evil.test"))

    assert {:ok, _socket} =
             Phoenix.ChannelTest.connect(DissonanceWeb.GuestSocket, %{
               "token" => session(guest(domain))
             })

    assert :error =
             Phoenix.ChannelTest.connect(DissonanceWeb.GuestSocket, %{
               "token" => session(local_user())
             })

    assert :error = Phoenix.ChannelTest.connect(DissonanceWeb.GuestSocket, %{})
  end

  test "a guest never opens the members' socket, with a token or a cookie", %{domain: domain} do
    token = session(guest(domain))
    assert :error = Phoenix.ChannelTest.connect(DissonanceWeb.UserSocket, %{"token" => token})

    assert {:ok, _} =
             Phoenix.ChannelTest.connect(DissonanceWeb.UserSocket, %{
               "token" => session(local_user())
             })
  end

  test "a message says where a guest author comes from", %{domain: domain} do
    author = guest(domain)

    message = %{
      id: "m",
      content: "oi",
      channel_id: "c",
      author_id: author.id,
      author: author,
      reply_to_id: nil,
      edited_at: nil,
      embeds: [],
      deleted: false,
      pinned: false,
      kind: "user",
      thread: nil,
      reactions: [],
      attachments: [],
      inserted_at: nil
    }

    assert %{authorHome: ^domain, authorName: "Ana"} = DissonanceWeb.MessageJSON.message(message)

    assert %{authorHome: nil} =
             DissonanceWeb.MessageJSON.message(%{message | author: local_user()})
  end
end
