defmodule DissonanceWeb.ServerPlanTest do
  @moduledoc "Hosting plans through the API: what the apps are told and what is refused."

  # Not async: turns billing on for the whole application.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Channels, Plans, Servers}

  defp insert_user(name \\ "Pessoa") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "planapi_#{n}@example.com",
      google_sub: "planapi_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp billing(on?) do
    before = Application.get_env(:dissonance, Plans)
    Application.put_env(:dissonance, Plans, billing: on?)

    on_exit(fn ->
      if before,
        do: Application.put_env(:dissonance, Plans, before),
        else: Application.delete_env(:dissonance, Plans)
    end)
  end

  defp invite_code(server, owner) do
    {:ok, invite} = Servers.create_invite(server, owner)
    invite.code
  end

  defp fill_members(server, owner, total) do
    for _ <- (Plans.member_count(server.id) + 1)..total//1 do
      {:ok, _} = Servers.consume_invite(invite_code(server, owner), insert_user())
    end
  end

  setup do
    owner = insert_user("Dona")
    %{owner: owner}
  end

  describe "with billing off" do
    test "the instance says so, and servers have no plan", %{conn: conn, owner: owner} do
      assert conn |> get(~p"/api/health") |> json_response(200) |> Map.fetch!("billing") == false

      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})

      assert conn |> as(owner) |> get(~p"/api/servers/#{server.id}/plan") |> json_response(200) ==
               %{"data" => nil}

      [listed] =
        conn |> as(owner) |> get(~p"/api/servers") |> json_response(200) |> Map.fetch!("data")

      assert listed["plan"] == nil
    end
  end

  describe "with billing on" do
    setup %{owner: owner} do
      billing(true)
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
      %{server: server}
    end

    test "the instance says so", %{conn: conn} do
      assert conn |> get(~p"/api/health") |> json_response(200) |> Map.fetch!("billing") == true
    end

    test "a member reads the plan, its limits and the usage", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      member = insert_user("Membro")
      {:ok, _} = Servers.consume_invite(invite_code(server, owner), member)

      data =
        conn
        |> as(member)
        |> get(~p"/api/servers/#{server.id}/plan")
        |> json_response(200)
        |> Map.fetch!("data")

      assert data["plan"] == "free"
      assert data["seats"] == 0

      assert data["limits"] == %{
               "members" => 10,
               "textChannels" => 3,
               "voiceChannels" => 3,
               "messagesShown" => 10_000,
               "emojis" => 10,
               "stickers" => 10,
               "sounds" => 10,
               "gifSearchesPerDay" => 20,
               "ownedServers" => 3,
               "customCover" => false,
               "clips" => false
             }

      assert data["usage"] == %{
               "members" => 2,
               "textChannels" => 1,
               "voiceChannels" => 0,
               "emojis" => 0,
               "stickers" => 0,
               "sounds" => 0
             }
    end

    test "a legacy server's limits are the ones every server has", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      {:ok, _} = Plans.set_plan(server, "legacy")

      data =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}/plan")
        |> json_response(200)
        |> Map.fetch!("data")

      assert data["plan"] == "legacy"

      assert data["limits"] == %{
               "emojis" => Dissonance.Emojis.max_emojis(),
               "stickers" => Dissonance.Stickers.max_stickers(),
               "sounds" => Dissonance.Soundboard.max_sounds()
             }
    end

    test "a paid server's member limit is its seats, never below the free plan's", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      read = fn ->
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}/plan")
        |> json_response(200)
        |> Map.fetch!("data")
      end

      {:ok, _} = Plans.set_plan(server, "paid", 25)
      data = read.()
      assert data["plan"] == "paid"
      assert data["seats"] == 25
      assert data["limits"]["members"] == 25

      # 5 seats: the free plan's 10 still hold.
      {:ok, _} = Plans.set_plan(server, "paid", 5)
      data = read.()
      assert data["seats"] == 5
      assert data["limits"]["members"] == 10
    end

    test "someone outside the server doesn't read its plan", %{conn: conn, server: server} do
      assert conn
             |> as(insert_user("De fora"))
             |> get(~p"/api/servers/#{server.id}/plan")
             |> json_response(403)
    end

    test "the server list and a new server carry the plan", %{conn: conn, owner: owner} do
      [listed] =
        conn |> as(owner) |> get(~p"/api/servers") |> json_response(200) |> Map.fetch!("data")

      assert listed["plan"] == "free"

      created =
        conn
        |> as(owner)
        |> post(~p"/api/servers", %{name: "Outra"})
        |> json_response(201)
        |> Map.fetch!("data")

      assert created["plan"] == "free"
    end

    test "a full server refuses whoever comes with an invite", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      fill_members(server, owner, 10)
      code = invite_code(server, owner)

      assert conn
             |> as(insert_user("Atrasado"))
             |> post(~p"/api/servers/join", %{code: code})
             |> json_response(403) ==
               %{"error" => "plan_limit", "limit" => "members", "max" => 10}
    end

    test "a fourth free server is refused", %{conn: conn, owner: owner} do
      for n <- 2..3, do: {:ok, _} = Servers.create_server(owner, %{name: "Casa #{n}"})

      assert conn |> as(owner) |> post(~p"/api/servers", %{name: "Casa 4"}) |> json_response(403) ==
               %{"error" => "plan_limit", "limit" => "ownedServers", "max" => 3}
    end

    test "a free server is not passed to someone who has 3", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      busy = insert_user("Ocupada")
      for n <- 1..3, do: {:ok, _} = Servers.create_server(busy, %{name: "Dela #{n}"})
      {:ok, _} = Servers.consume_invite(invite_code(server, owner), busy)

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/transfer", %{user_id: busy.id})
             |> json_response(403) == %{
               "error" => "plan_limit",
               "limit" => "ownedServers",
               "max" => 3
             }
    end

    test "a fourth text channel is refused", %{conn: conn, owner: owner, server: server} do
      for n <- 2..3,
          do: {:ok, _} = Channels.create_channel(server, %{name: "canal-#{n}", type: "text"})

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/channels", %{name: "canal-4", type: "text"})
             |> json_response(403) == %{
               "error" => "plan_limit",
               "limit" => "textChannels",
               "max" => 3
             }

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/channels", %{name: "voz", type: "voice"})
             |> json_response(201)
    end

    test "the emoji, sticker and sound lists carry the plan's limit", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      for kind <- ["emojis", "stickers", "sounds"] do
        assert conn
               |> as(owner)
               |> get("/api/servers/#{server.id}/#{kind}")
               |> json_response(200)
               |> Map.fetch!("limit") == 10
      end

      {:ok, _} = Plans.set_plan(server, "paid", 5)

      assert conn
             |> as(owner)
             |> get(~p"/api/servers/#{server.id}/emojis")
             |> json_response(200)
             |> Map.fetch!("limit") ==
               Dissonance.Emojis.max_emojis()
    end

    test "a cover is refused, and one from paid days is kept but not shown", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      assert conn
             |> as(owner)
             |> patch(~p"/api/servers/#{server.id}", %{
               banner_from: "#7667F5",
               banner_to: "#35C98A"
             })
             |> json_response(403) == %{
               "error" => "plan_limit",
               "limit" => "customCover",
               "max" => nil
             }

      {:ok, paid} = Plans.set_plan(server, "paid", 5)

      shown =
        conn
        |> as(owner)
        |> patch(~p"/api/servers/#{server.id}", %{banner_from: "#7667F5", banner_to: "#35C98A"})
        |> json_response(200)
        |> Map.fetch!("data")

      assert {shown["bannerFrom"], shown["bannerTo"]} == {"#7667F5", "#35C98A"}

      {:ok, _} = Plans.set_plan(paid, "free")

      detail =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}")
        |> json_response(200)
        |> Map.fetch!("data")

      assert {detail["bannerFrom"], detail["bannerTo"]} == {nil, nil}

      [listed] =
        conn |> as(owner) |> get(~p"/api/servers") |> json_response(200) |> Map.fetch!("data")

      assert {listed["bannerFrom"], listed["bannerTo"]} == {nil, nil}

      # The settings screen saves the profile with the (default) cover it was shown.
      conn
      |> as(owner)
      |> patch(~p"/api/servers/#{server.id}", %{
        description: "Oi",
        banner_from: nil,
        banner_to: nil
      })
      |> json_response(200)

      kept = Servers.get_server(server.id)
      assert {kept.banner_from, kept.banner_to} == {"#7667F5", "#35C98A"}
    end

    test "a clip is refused; a plain message is not", %{conn: conn, owner: owner, server: server} do
      [channel] = Channels.list_channels(server)
      id = Ecto.UUID.generate()

      clip = %{
        id: id,
        url: "/uploads/#{id}.webm",
        filename: "clipe.webm",
        size: 4,
        content_type: "video/webm",
        expires: "1d"
      }

      assert conn
             |> as(owner)
             |> post(~p"/api/channels/#{channel.id}/messages", %{
               content: "🎬 Clipe",
               attachments: [clip]
             })
             |> json_response(403) == %{"error" => "plan_limit", "limit" => "clips", "max" => nil}

      assert Repo.aggregate(Dissonance.Messaging.Message, :count) == 0

      assert conn
             |> as(owner)
             |> post(~p"/api/channels/#{channel.id}/messages", %{content: "oi"})
             |> json_response(201)
    end
  end
end
