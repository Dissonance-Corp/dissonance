defmodule Dissonance.FederationNotifyTest.Peer do
  @moduledoc "The other instance: it answers its card and tells the test what it was asked."
  use Plug.Router

  plug Plug.Parsers, parsers: [:json], json_decoder: Jason
  plug :match
  plug :dispatch

  get "/api/federation/instance" do
    conn
    |> put_resp_content_type("application/json")
    |> send_resp(200, Jason.encode!(:persistent_term.get({__MODULE__, :card})))
  end

  post "/api/federation/v1/notify" do
    send(:persistent_term.get({__MODULE__, :test}), {:peer, :notify, conn.body_params})
    send_resp(conn, 204, "")
  end
end

defmodule Dissonance.FederationNotifyTest do
  @moduledoc """
  Notifications for someone visiting a server on another instance (docs/federation.md
  section 10). This instance is `a.test`; `Peer` is the other one.
  """
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.{Accounts, Federation}
  alias Dissonance.Accounts.User
  alias Dissonance.Federation.{Cards, Keys, Notify, Peers}
  alias Dissonance.FederationNotifyTest.Peer

  @bruno "6f1c0d7e-8a52-4a8e-9d6f-0e3b3c2f1a10"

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
      name: "Casa do Bruno",
      keys: [%{id: Keys.key_id(public), publicKey: Base.url_encode64(public, padding: false)}]
    })

    :persistent_term.put({Peer, :test}, self())
    {:ok, _} = Peers.add(domain, nil, nil)
    %{domain: domain, ana: local("ana")}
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

  describe "visited here" do
    setup ctx do
      {:ok, bruno} =
        Cards.upsert(ctx.domain, %{
          "id" => @bruno,
          "username" => "bruno",
          "displayName" => "Bruno"
        })

      %{
        bruno: bruno,
        server: %{id: Ecto.UUID.generate(), name: "Sala"},
        channel: %{id: Ecto.UUID.generate()}
      }
    end

    test "a guest mentioned here is notified by their home: where, never the text", ctx do
      people = [ctx.ana.id, ctx.bruno.id]
      Notify.channel(people, ctx.server, ctx.channel, %{content: "oi @Bruno, segredo"})

      assert_received {:peer, :notify, body}

      assert body == %{
               "person" => @bruno,
               "kind" => "mention",
               "server" => "Sala",
               "serverId" => ctx.server.id,
               "channelId" => ctx.channel.id
             }

      # Everyone is someone too; a message that mentions nobody is no news.
      Notify.channel(people, ctx.server, ctx.channel, %{content: "@everyone reunião"})
      assert_received {:peer, :notify, _}
      Notify.channel(people, ctx.server, ctx.channel, %{content: "só conversa"})
      refute_received {:peer, :notify, _}

      # Using the app here: they see it here.
      {:ok, _} =
        DissonanceWeb.Presence.track(self(), "presence:global", ctx.bruno.id, %{status: "online"})

      Notify.channel(people, ctx.server, ctx.channel, %{content: "@Bruno"})
      refute_received {:peer, :notify, _}
    end
  end

  describe "their home here" do
    setup ctx do
      Repo.insert_all("federation_guest_grants", [
        %{
          user_id: Ecto.UUID.dump!(ctx.ana.id),
          domain: ctx.domain,
          last_issued_at: DateTime.utc_now() |> DateTime.truncate(:second)
        }
      ])

      {:ok, _} = Dissonance.Push.register_token(ctx.ana, String.duplicate("t", 64))
      :ok
    end

    defp mention(ctx),
      do: %{
        "person" => ctx.ana.id,
        "kind" => "mention",
        "server" => "Sala",
        "serverId" => Ecto.UUID.generate(),
        "channelId" => Ecto.UUID.generate()
      }

    test "notifies only who turned it on for that instance", ctx do
      assert :ok = Notify.handle(ctx.domain, mention(ctx))
      refute_received {:push, _}

      {:ok, {token, _}} = Accounts.create_session(ctx.ana)
      api = fn -> build_conn() |> put_req_header("authorization", "Bearer " <> token) end

      assert [%{"domain" => domain, "notify" => true}] =
               api.()
               |> patch("/api/federation/connections/#{ctx.domain}", %{notify: true})
               |> json_response(200)
               |> Map.fetch!("data")

      assert domain == ctx.domain

      assert :ok = Notify.handle(ctx.domain, mention(ctx))
      assert_received {:push, [push]}
      assert push.title == "Sala (Casa do Bruno)"
      assert push.url =~ "/app/federation/go?"
      assert push.url =~ URI.encode_www_form(ctx.domain)

      # An instance they never visited can't be turned on, and asks for nothing.
      assert api.()
             |> patch("/api/federation/connections/elsewhere.test", %{notify: true})
             |> json_response(404)

      assert :ok = Notify.handle("elsewhere.test", mention(ctx))
      refute_received {:push, _}
    end

    test "is limited per person", ctx do
      :ok = Notify.set(ctx.ana, ctx.domain, true)
      results = for _ <- 1..12, do: Notify.handle(ctx.domain, mention(ctx))
      assert {:error, :rate_limited} in results
    end
  end
end
