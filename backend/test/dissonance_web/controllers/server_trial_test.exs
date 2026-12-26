defmodule DissonanceWeb.ServerTrialTest do
  @moduledoc """
  The trial (docs/hosting-plans.md, section 4): a new server's first 3 days as a paid one,
  with up to 20 members, when its owner wants them.
  """

  # Not async: turns billing on and swaps the provider for the whole application.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Billing, Channels, Emojis, Plans, Servers}
  alias Dissonance.Billing.FakeProvider
  alias Dissonance.Plans.Plan
  alias Dissonance.Servers.Server

  defp insert_user(name \\ "Pessoa") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "trial_#{n}@example.com",
      google_sub: "trial_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp put_env(key, value) do
    before = Application.get_env(:dissonance, key)
    Application.put_env(:dissonance, key, value)

    on_exit(fn ->
      if before == nil,
        do: Application.delete_env(:dissonance, key),
        else: Application.put_env(:dissonance, key, before)
    end)
  end

  defp join(server, user \\ insert_user()) do
    {:ok, invite} = Servers.create_invite(server, Repo.get!(User, server.owner_id))
    Servers.consume_invite(invite.code, user)
  end

  defp reload(%Server{id: id}), do: Repo.get!(Server, id)

  # The trial ended that long ago.
  defp end_trial(server, seconds_ago \\ 60) do
    past = DateTime.utc_now() |> DateTime.add(-seconds_ago, :second) |> DateTime.truncate(:second)
    Repo.update_all(from(s in Server, where: s.id == ^server.id), set: [trial_ends_at: past])
    reload(server)
  end

  setup do
    put_env(Plans, billing: true)
    %{owner: insert_user("Dona")}
  end

  describe "starting a server on trial" do
    test "is what the owner gets when asking for it: 3 days as a paid server", %{owner: owner} do
      assert Plans.trial_days() == 3
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)

      assert server.plan == "trial"

      assert DateTime.diff(server.trial_ends_at, DateTime.utc_now()) in (3 * 86_400 - 10)..(3 *
                                                                                              86_400)
    end

    test "is not what happens without asking", %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
      assert {server.plan, server.trial_ends_at} == {"free", nil}

      {:ok, server} = Servers.create_server(owner, %{name: "Outra"}, trial: false)
      assert server.plan == "free"
    end

    test "lasts as long as the trial plan's row says", %{owner: owner} do
      Repo.get!(Plan, "trial")
      |> Ecto.Changeset.change(limits: %{"members" => 20, "days" => 7})
      |> Repo.update!()

      assert Plans.trial_days() == 7
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)
      assert DateTime.diff(server.trial_ends_at, DateTime.utc_now()) > 6 * 86_400
    end

    test "is not on offer where hosting is not charged", %{owner: owner} do
      put_env(Plans, billing: false)

      assert Plans.trial_days() == nil
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)
      assert {server.plan, server.trial_ends_at} == {"legacy", nil}
    end

    test "counts among the free servers one person can own", %{owner: owner} do
      for n <- 1..2,
          do: {:ok, _} = Servers.create_server(owner, %{name: "Teste #{n}"}, trial: true)

      {:ok, _} = Servers.create_server(owner, %{name: "Gratuito"})

      assert Servers.create_server(owner, %{name: "Mais um"}, trial: true) ==
               {:error, {:plan_limit, :owned_servers, 3}}

      assert Servers.create_server(owner, %{name: "Mais um"}) ==
               {:error, {:plan_limit, :owned_servers, 3}}
    end
  end

  describe "a server on trial" do
    setup %{owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)
      %{server: server}
    end

    test "has the paid plan's limits, with up to 20 members", %{server: server} do
      assert Plans.limits(server) == %{members: 20}

      for n <- 1..5,
          do:
            assert(
              {:ok, _} = Channels.create_channel(server, %{name: "canal-#{n}", type: "text"})
            )

      assert Emojis.max_emojis(server) == Emojis.max_emojis()

      assert {:ok, _} =
               Servers.update_server(server, %{
                 "banner_from" => "#111111",
                 "banner_to" => "#222222"
               })

      assert Plans.check_clips(server, [%{"expires" => "1d"}]) == :ok
      assert Plans.messages_cutoff(server) == nil

      for _ <- 1..19, do: {:ok, _} = join(server)
      assert join(server) == {:error, {:plan_limit, :members, 20}}
    end

    test "its members search GIFs without the free limit", %{server: server, owner: owner} do
      assert Plans.gif_searches_per_day(owner.id) == nil
      {:ok, _} = Plans.set_plan(server, "free")
      assert Plans.gif_searches_per_day(owner.id) == 20
    end

    test "runs to its end, then is a free server that keeps what it made", %{server: server} do
      for n <- 1..5,
          do: {:ok, _} = Channels.create_channel(server, %{name: "canal-#{n}", type: "text"})

      {:ok, covered} =
        Servers.update_server(server, %{"banner_from" => "#111111", "banner_to" => "#222222"})

      # Not over yet.
      assert Plans.expire_trials() == []
      assert reload(server).plan == "trial"

      end_trial(server)
      assert [%Server{plan: "free"}] = Plans.expire_trials()

      free = reload(server)
      assert free.plan == "free"
      # The end of the trial is kept: a server has one.
      assert free.trial_ends_at
      assert Plans.channel_count(free.id, "text") == 6

      assert {:error, {:plan_limit, :text_channels, 3}} =
               Channels.create_channel(free, %{name: "mais", type: "text"})

      # The cover is kept and the default one is shown.
      assert {free.banner_from, free.banner_to} == {covered.banner_from, covered.banner_to}
      assert Plans.cover(free) == {nil, nil}

      assert Plans.expire_trials() == []
    end

    test "tells the members' apps when it ends", %{server: server, owner: owner} do
      DissonanceWeb.Endpoint.subscribe("user:#{owner.id}")
      end_trial(server)
      Plans.expire_trials()

      assert_receive %Phoenix.Socket.Broadcast{event: "server_changed", payload: %{serverId: id}}
      assert id == server.id
    end
  end

  describe "subscribing during the trial" do
    setup %{owner: owner} do
      start_supervised!(FakeProvider)
      put_env(:billing_provider, FakeProvider)
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)
      %{server: server}
    end

    defp subscribe(server, owner, seats) do
      {:ok, subscription} =
        Billing.start_checkout(reload(server), owner, %{cycle: "monthly", seats: seats})

      FakeProvider.pay(subscription.id)
      {:ok, subscription} = Billing.sync(subscription)
      subscription
    end

    test "keeps the server paid, with no gap, and the trial's end no longer matters", %{
      owner: owner,
      server: server
    } do
      subscribe(server, owner, 5)
      assert {reload(server).plan, reload(server).seats} == {"paid", 5}

      end_trial(server)
      assert Plans.expire_trials() == []
      assert reload(server).plan == "paid"
    end

    test "an unpaid checkout leaves the trial running", %{owner: owner, server: server} do
      {:ok, unpaid} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})
      {:ok, _} = Billing.sync(unpaid)
      Billing.apply_to_server(server.id)

      assert reload(server).plan == "trial"
    end

    test "when the paid seats end the server is free, not on trial again", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)

      FakeProvider.set(subscription.id, %{
        status: :cancelled,
        paid_until: ~U[2020-01-01 00:00:00Z]
      })

      {:ok, _} = Billing.sync(subscription)

      assert reload(server).plan == "free"
    end
  end

  describe "through the API" do
    test "the instance says how long a trial is", %{conn: conn} do
      assert conn
             |> get(~p"/api/health")
             |> json_response(200)
             |> Map.take(["billing", "trialDays"]) ==
               %{"billing" => true, "trialDays" => 3}

      put_env(Plans, billing: false)

      assert conn
             |> get(~p"/api/health")
             |> json_response(200)
             |> Map.take(["billing", "trialDays"]) ==
               %{"billing" => false, "trialDays" => nil}
    end

    test "a server is created on trial, and says when it ends", %{conn: conn, owner: owner} do
      created =
        conn
        |> as(owner)
        |> post(~p"/api/servers", %{name: "Casa", trial: true})
        |> json_response(201)
        |> Map.fetch!("data")

      assert created["plan"] == "trial"
      {:ok, ends, _} = DateTime.from_iso8601(created["trialEndsAt"])
      assert DateTime.diff(ends, DateTime.utc_now()) > 2 * 86_400

      plan =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{created["id"]}/plan")
        |> json_response(200)
        |> Map.fetch!("data")

      assert plan["plan"] == "trial"
      assert plan["trialEndsAt"] == created["trialEndsAt"]
      assert plan["limits"]["members"] == 20
      refute Map.has_key?(plan["limits"], "textChannels")
    end

    test "a server created without it is free and says nothing about a trial", %{
      conn: conn,
      owner: owner
    } do
      created =
        conn
        |> as(owner)
        |> post(~p"/api/servers", %{name: "Casa"})
        |> json_response(201)
        |> Map.fetch!("data")

      assert {created["plan"], created["trialEndsAt"]} == {"free", nil}
    end

    test "after the trial the server no longer says when it ended", %{conn: conn, owner: owner} do
      {:ok, server} = Servers.create_server(owner, %{name: "Casa"}, trial: true)
      end_trial(server)
      Plans.expire_trials()

      [listed] =
        conn |> as(owner) |> get(~p"/api/servers") |> json_response(200) |> Map.fetch!("data")

      assert {listed["plan"], listed["trialEndsAt"]} == {"free", nil}
    end
  end
end
