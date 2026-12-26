defmodule Dissonance.FederationReportsTest.Peer do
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

  post "/api/federation/v1/reports" do
    send(:persistent_term.get({__MODULE__, :test}), {:peer, :reports, conn.body_params})
    conn |> put_resp_content_type("application/json") |> send_resp(201, ~s({"report":"x"}))
  end
end

defmodule Dissonance.FederationReportsTest do
  @moduledoc """
  Reports across instances (docs/federation.md section 11): passing one on to the team of
  the reported person's home, and receiving one. This instance is `a.test`; `Peer` is the
  other one.
  """
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query

  alias Dissonance.{Accounts, Federation, Reports}
  alias Dissonance.Accounts.User
  alias Dissonance.DirectMessaging.{Conversation, ConversationMember, DirectMessage}
  alias Dissonance.Federation.{Cards, Keys, Peers}
  alias Dissonance.Federation.Reports, as: FedReports
  alias Dissonance.FederationReportsTest.Peer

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
      keys: [%{id: Keys.key_id(public), publicKey: Base.url_encode64(public, padding: false)}]
    })

    :persistent_term.put({Peer, :test}, self())
    {:ok, _} = Peers.add(domain, nil, nil)
    %{domain: domain, ana: local("ana")}
  end

  defp local(name, attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(
      Map.merge(
        %{email: "#{name}_#{n}@example.com", google_sub: "#{name}_#{n}", display_name: name},
        attrs
      )
    )
    |> Ecto.Changeset.put_change(:username, "#{name}#{n}")
    |> Repo.insert!()
  end

  # An encrypted message (the server has no text; `_text` only says what it was).
  defp say(c, author, _text, ago) do
    at = NaiveDateTime.utc_now() |> NaiveDateTime.add(-ago) |> NaiveDateTime.truncate(:second)

    Repo.insert!(%DirectMessage{
      conversation_id: c.id,
      author_id: author.id,
      encrypted: true,
      inserted_at: at
    })
  end

  describe "passing one on" do
    setup ctx do
      {:ok, bruno} =
        Cards.upsert(ctx.domain, %{
          "id" => @bruno,
          "username" => "bruno",
          "displayName" => "Bruno"
        })

      c = Repo.insert!(%Conversation{kind: "direct"})

      for u <- [ctx.ana, bruno],
          do: Repo.insert!(%ConversationMember{conversation_id: c.id, user_id: u.id})

      first = say(c, ctx.ana, "oi", 20)
      bad = say(c, bruno, "ofensa", 10)

      {:ok, report} =
        Reports.report_dm(ctx.ana, c.id, bad.id, "me ofendeu", [
          %{"id" => first.id, "content" => "oi"},
          %{"id" => bad.id, "content" => "ofensa"}
        ])

      %{bruno: bruno, report: report, bad: bad}
    end

    test "goes to their home's team, without who made it", ctx do
      assert FedReports.pass_on_to(ctx.report) == ctx.domain

      admin = local("staff", %{role: "admin"}) |> Dissonance.TeamFixtures.team_ready()
      {:ok, {token, _}} = Accounts.create_session(admin)

      data =
        build_conn()
        |> init_test_session(%{token: token})
        |> post("/api/admin/reports/#{ctx.report.id}/pass-on")
        |> json_response(200)
        |> Map.fetch!("data")

      assert {data["passedTo"], data["passOnTo"]} == {ctx.domain, nil}

      assert_received {:peer, :reports, body}

      assert {body["person"], body["reason"], body["messageId"]} ==
               {@bruno, "me ofendeu", ctx.bad.id}

      refute Map.has_key?(body, "reporter")
      refute inspect(body) =~ ctx.ana.id

      # Their person by their id and name there; nobody else's id or name; no files.
      assert [
               %{"authorId" => nil, "authorName" => nil, "content" => "oi"},
               %{"authorId" => @bruno, "provided" => true}
             ] =
               body["messages"]

      refute Enum.any?(body["messages"], &(&1["authorName"] == ctx.ana.display_name))

      assert Enum.all?(body["messages"], &(&1["attachments"] == []))

      # Logged, and once.
      assert Repo.exists?(
               from l in Dissonance.Accounts.AdminLog, where: l.action == "report.pass_on"
             )

      assert {:error, :not_possible} = FedReports.pass_on(Reports.get_report(ctx.report.id))
    end

    test "only about someone of another instance", ctx do
      carla = local("carla")
      c = Repo.insert!(%Conversation{kind: "direct"})

      for u <- [ctx.ana, carla],
          do: Repo.insert!(%ConversationMember{conversation_id: c.id, user_id: u.id})

      bad = say(c, carla, "x", 5)
      {:ok, report} = Reports.report_dm(ctx.ana, c.id, bad.id, nil)
      assert FedReports.pass_on_to(report) == nil
      assert {:error, :not_possible} = FedReports.pass_on(report)
    end
  end

  describe "receiving one" do
    defp passed(ctx, extra \\ %{}) do
      Map.merge(
        %{
          "report" => Ecto.UUID.generate(),
          "person" => ctx.ana.id,
          "messageId" => Ecto.UUID.generate(),
          "reason" => "spam",
          "messages" => [
            %{
              "id" => "m1",
              "authorId" => ctx.ana.id,
              "authorName" => "Ana",
              "content" => "compre já",
              "provided" => true,
              "encrypted" => true
            },
            %{
              "id" => "m2",
              "authorId" => "someone-there",
              "authorName" => "Eva",
              "content" => "pare",
              "secret" => "x"
            }
          ]
        },
        extra
      )
    end

    test "is a report about one of this instance's people, from that instance, without a reporter",
         ctx do
      body = passed(ctx)
      assert {:ok, report} = FedReports.receive_report(ctx.domain, body)
      report = Reports.get_report(report.id)

      assert {report.reported_id, report.reporter_id, report.source_domain} ==
               {ctx.ana.id, nil, ctx.domain}

      assert report.status == "open"

      # Only known fields; an author is named only when it is the person here.
      assert [%{"authorId" => id, "provided" => true}, %{"authorId" => nil} = second] =
               report.messages

      assert id == ctx.ana.id
      refute Map.has_key?(second, "secret")

      # Passed on again: the same report.
      assert {:ok, again} = FedReports.receive_report(ctx.domain, body)
      assert again.id == report.id
    end

    test "not about someone who isn't of this instance", ctx do
      assert {:error, :not_found} =
               FedReports.receive_report(
                 ctx.domain,
                 passed(ctx, %{"person" => Ecto.UUID.generate()})
               )
    end
  end
end
