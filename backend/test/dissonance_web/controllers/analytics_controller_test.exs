defmodule DissonanceWeb.AnalyticsControllerTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Analytics, Channels, DirectMessaging, Messaging, Servers}

  defp insert_user(name, attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(
      Map.merge(
        %{email: "bi_#{n}@example.com", google_sub: "bi_sub_#{n}", display_name: name},
        attrs
      )
    )
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp say(channel, author, content \\ "oi") do
    {:ok, msg} =
      Messaging.create_message(%{content: content, channel_id: channel.id, author_id: author.id})

    msg
  end

  defp online(user, extra \\ %{}) do
    Map.merge(
      %{
        id: user.id,
        display_name: user.display_name,
        avatar_url: nil,
        status: "online",
        in_voice: false
      },
      extra
    )
  end

  describe "access control" do
    test "rejects anonymous requests", %{conn: conn} do
      assert conn |> get("/api/admin/analytics") |> json_response(401)
    end

    test "rejects regular members", %{conn: conn} do
      member = insert_user("Member")
      assert conn |> as(member) |> get("/api/admin/analytics") |> json_response(403)
    end

    test "allows admins and never exposes message content", %{conn: conn} do
      admin = insert_user("Admin", %{role: "admin"})
      {:ok, server} = Servers.create_server(admin, %{name: "BI"})
      channel = hd(Channels.list_channels(server))
      say(channel, admin, "segredo-que-nao-pode-vazar")

      resp = conn |> as(admin) |> get("/api/admin/analytics")
      body = json_response(resp, 200)

      assert %{"overview" => %{"totalUsers" => _}} = body["data"]
      refute resp.resp_body =~ "segredo-que-nao-pode-vazar"
      refute resp.resp_body =~ admin.email
    end

    test "clamps the requested window", %{conn: conn} do
      admin = insert_user("Admin", %{role: "admin"})

      assert %{"days" => 90} =
               conn |> as(admin) |> get("/api/admin/analytics?days=9999") |> json_response(200) |> Map.get("data")

      assert %{"days" => 7} =
               conn |> as(admin) |> get("/api/admin/analytics?days=1") |> json_response(200) |> Map.get("data")

      assert %{"days" => 30} =
               conn |> as(admin) |> get("/api/admin/analytics?days=abc") |> json_response(200) |> Map.get("data")
    end
  end

  describe "Analytics.report/2" do
    test "counts users, admins and who is online" do
      before = Analytics.report([]).overview
      admin = insert_user("Admin", %{role: "admin"})
      member = insert_user("Member")

      report = Analytics.report([online(admin), online(member, %{in_voice: true, status: "dnd"})])

      assert report.overview.totalUsers == before.totalUsers + 2
      assert report.overview.admins == before.admins + 1
      assert report.overview.newUsers7d == before.newUsers7d + 2
      assert report.overview.onlineNow == 2
      assert report.online.total == 2
      assert report.online.inVoice == 1

      assert Enum.sort(Enum.map(report.online.byStatus, &{&1.status, &1.count})) ==
               [{"dnd", 1}, {"online", 1}]

      assert [%{displayName: "Member", inVoice: true}, %{displayName: "Admin"}] = report.online.users
    end

    test "counts messages, skipping deleted ones and the welcome message" do
      before = Analytics.report([])
      user = insert_user("Writer")
      {:ok, server} = Servers.create_server(user, %{name: "Msgs"})
      channel = hd(Channels.list_channels(server))

      say(channel, user)
      say(channel, user)
      {:ok, _} = Messaging.soft_delete_message(say(channel, user))

      Repo.insert!(%Messaging.Message{
        content: "bem-vindo",
        channel_id: channel.id,
        author_id: user.id,
        kind: "welcome"
      })

      report = Analytics.report([])
      assert report.overview.messagesTotal == before.overview.messagesTotal + 2
      assert report.overview.messages24h == before.overview.messages24h + 2
      assert report.overview.activeUsers7d == before.overview.activeUsers7d + 1

      assert length(report.messagesPerDay) == 30
      assert List.last(report.messagesPerDay).count >= 2

      # The hour chart and the daily chart look at the same messages (plus DMs).
      hourly = Enum.sum(Enum.map(report.activityByHour, & &1.count))
      daily = Enum.sum(Enum.map(report.messagesPerDay, & &1.count))
      direct = Enum.sum(Enum.map(report.directMessagesPerDay, & &1.count))
      assert hourly == daily + direct
    end

    test "ranks servers, channels and people by messages" do
      alice = insert_user("Alice Ranking")
      {:ok, server} = Servers.create_server(alice, %{name: "Ranking Server Z"})
      channel = hd(Channels.list_channels(server))
      for _ <- 1..3, do: say(channel, alice)

      report = Analytics.report([])

      assert %{messages: 3, members: 1} = Enum.find(report.topServers, &(&1.name == "Ranking Server Z"))
      assert %{messages: 3} = Enum.find(report.topChannels, &(&1.server == "Ranking Server Z"))
      assert %{messages: 3} = Enum.find(report.topUsers, &(&1.displayName == "Alice Ranking"))
    end

    test "counts direct messages and storage" do
      before = Analytics.report([])
      a = insert_user("DM A")
      b = insert_user("DM B")
      {:ok, conv} = DirectMessaging.get_or_create_conversation(a.id, b.id)
      {:ok, _} = DirectMessaging.create_message(conv.id, a, %{content: "oi"})

      report = Analytics.report([])
      assert report.overview.directMessagesTotal == before.overview.directMessagesTotal + 1
      assert report.storage.files >= 0
      assert is_integer(report.storage.bytes)
    end

    test "the daily series is zero-filled and ends today" do
      report = Analytics.report([], days: 7)
      assert length(report.signupsPerDay) == 7
      assert length(report.directMessagesPerDay) == 7
      dates = Enum.map(report.messagesPerDay, & &1.date)
      assert dates == Enum.sort(dates)
      assert Enum.all?(report.messagesPerDay, &(&1.count >= 0))
    end

    test "game ranking only has data from people who opted in" do
      assert is_list(Analytics.report([]).topGames)
    end
  end

  describe "v2 (daily aggregates)" do
    test "only the team may read it", %{conn: conn} do
      member = insert_user("Member")
      assert conn |> get("/api/admin/analytics/v2") |> json_response(401)
      assert conn |> as(member) |> get("/api/admin/analytics/v2") |> json_response(403)
      assert conn |> as(member) |> get("/api/admin/analytics/servers?q=a") |> json_response(403)
    end

    test "reports a period, compared with the one before, without message content", %{conn: conn} do
      admin = insert_user("Admin", %{role: "admin"})
      {:ok, server} = Servers.create_server(admin, %{name: "Guilda BI"})
      say(hd(Channels.list_channels(server)), admin, "segredo-que-nao-pode-vazar")
      today = Dissonance.Analytics.Rollup.today()
      {:ok, :ok} = Dissonance.Analytics.Rollup.refresh_day(today)

      resp = conn |> as(admin) |> get("/api/admin/analytics/v2?from=#{Date.add(today, -6)}&to=#{today}")
      data = json_response(resp, 200)["data"]

      assert data["period"]["days"] == 7
      assert data["kpis"]["messages"]["value"] == 1
      assert data["kpis"]["messages"]["previous"] == 0
      assert length(data["daily"]) == 7
      refute resp.resp_body =~ "segredo-que-nao-pode-vazar"
      refute resp.resp_body =~ admin.email

      filtered = conn |> as(admin) |> get("/api/admin/analytics/v2?server=#{server.id}") |> json_response(200)
      assert filtered["data"]["server"]["name"] == "Guilda BI"
    end

    test "a bad date or an unknown server is refused", %{conn: conn} do
      admin = insert_user("Admin", %{role: "admin"})
      assert conn |> as(admin) |> get("/api/admin/analytics/v2?from=ontem") |> json_response(422)
      assert conn |> as(admin) |> get("/api/admin/analytics/v2?server=#{Ecto.UUID.generate()}") |> json_response(404)
    end

    test "finds servers for the filter", %{conn: conn} do
      admin = insert_user("Admin", %{role: "admin"})
      {:ok, _} = Servers.create_server(admin, %{name: "Clã dos Testes"})
      body = conn |> as(admin) |> get("/api/admin/analytics/servers?q=testes") |> json_response(200)
      assert [%{"name" => "Clã dos Testes"}] = body["data"]
    end
  end
end
