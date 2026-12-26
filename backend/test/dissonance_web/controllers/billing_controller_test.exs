defmodule DissonanceWeb.BillingControllerTest do
  @moduledoc "Paying for a server's seats through the API (docs/hosting-plans.md, step 3)."

  # Not async: turns billing on and swaps the provider for the whole application.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Billing, Plans, Servers}
  alias Dissonance.Billing.FakeProvider

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "billingapi_#{n}@example.com",
      google_sub: "billingapi_sub_#{n}",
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

  defp join(server, owner, user) do
    {:ok, invite} = Servers.create_invite(server, owner)
    {:ok, _} = Servers.consume_invite(invite.code, user)
    user
  end

  setup do
    start_supervised!(FakeProvider)
    put_env(Plans, billing: true)
    put_env(:billing_provider, FakeProvider)

    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    member = join(server, owner, insert_user("Membro"))
    %{owner: owner, member: member, server: server}
  end

  describe "GET /api/servers/:id/billing" do
    test "tells the owner what is on sale and how many seats a purchase needs", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      data =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}/billing")
        |> json_response(200)
        |> Map.fetch!("data")

      assert data["selling"] == true
      assert data["canBuy"] == true
      # Real payments, and no terms published, unless the instance says otherwise.
      assert data["testMode"] == false
      assert data["termsUrl"] == nil

      assert data["prices"] == [
               %{"cycle" => "monthly", "currency" => "BRL", "amountCents" => 490},
               %{"cycle" => "yearly", "currency" => "BRL", "amountCents" => 3990}
             ]

      assert data["seats"] == 0
      # The owner and the member.
      assert data["minSeats"] == 2
      assert data["maxSeats"] == 5000
      assert data["subscriptions"] == []
    end

    test "a member reads it, and can buy too once the owner made the server paid", %{
      conn: conn,
      owner: owner,
      member: member,
      server: server
    } do
      read = fn user ->
        conn
        |> as(user)
        |> get(~p"/api/servers/#{server.id}/billing")
        |> json_response(200)
        |> Map.fetch!("data")
      end

      data = read.(member)
      assert data["selling"] == true
      assert {data["canBuy"], data["ownerStarts"]} == {false, true}
      assert {read.(owner)["canBuy"], read.(owner)["ownerStarts"]} == {true, false}

      {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 2})
      FakeProvider.pay(subscription.id)
      {:ok, _} = Billing.sync(subscription)

      data = read.(member)
      assert {data["canBuy"], data["ownerStarts"]} == {true, false}
      assert data["seatsShort"] == 0
    end

    test "says how many seats a paid server lacks for its members", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 2})
      FakeProvider.pay(subscription.id)
      {:ok, _} = Billing.sync(subscription)

      # Two more people than seats (put there as a late payment would find them).
      for name <- ["Terceira", "Quarto"],
          do: {:ok, _} = Servers.add_member(server, insert_user(name))

      billing =
        conn |> as(owner) |> get(~p"/api/servers/#{server.id}/billing") |> json_response(200)

      assert billing["data"]["seatsShort"] == 2
      assert billing["data"]["minSeats"] == 2

      plan = conn |> as(owner) |> get(~p"/api/servers/#{server.id}/plan") |> json_response(200)
      assert plan["data"]["plan"] == "paid"
      assert plan["data"]["seatsShort"] == 2
      # The free plan's limits, while it lasts.
      assert plan["data"]["limits"]["members"] == 10
      assert plan["data"]["limits"]["textChannels"] == 3
    end

    test "says when payments are a rehearsal, and where the terms are", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      put_env(Billing, test_mode: true, terms_url: "https://chat.test/termos")

      data =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}/billing")
        |> json_response(200)
        |> Map.fetch!("data")

      assert data["testMode"] == true
      assert data["termsUrl"] == "https://chat.test/termos"
    end

    test "lists who pays, and which subscription is mine", %{
      conn: conn,
      owner: owner,
      member: member,
      server: server
    } do
      {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})
      FakeProvider.pay(subscription.id, ~U[2026-12-21 23:59:59Z])
      {:ok, _} = Billing.sync(subscription)

      for {viewer, mine} <- [{owner, true}, {member, false}] do
        data =
          conn
          |> as(viewer)
          |> get(~p"/api/servers/#{server.id}/billing")
          |> json_response(200)
          |> Map.fetch!("data")

        assert data["seats"] == 5

        assert [
                 %{
                   "id" => id,
                   "payerName" => "Dona",
                   "mine" => ^mine,
                   "seats" => 5,
                   "cycle" => "monthly",
                   "currency" => "BRL",
                   "amountCents" => 2450,
                   "status" => "active",
                   "counts" => true,
                   "paidUntil" => "2026-12-21T23:59:59Z"
                 }
               ] = data["subscriptions"]

        assert id == subscription.id
      end
    end

    test "nobody buys for a legacy server", %{conn: conn, owner: owner, server: server} do
      {:ok, _} = Plans.set_plan(server, "legacy")

      data =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}/billing")
        |> json_response(200)
        |> Map.fetch!("data")

      assert data["canBuy"] == false
    end

    test "says nothing is sold when the provider is not set up", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      FakeProvider.configure(false)

      data =
        conn
        |> as(owner)
        |> get(~p"/api/servers/#{server.id}/billing")
        |> json_response(200)
        |> Map.fetch!("data")

      assert data["selling"] == false
      assert data["canBuy"] == false
      assert data["prices"] == []
    end

    test "is null where the instance has no plans", %{conn: conn, owner: owner, server: server} do
      put_env(Plans, billing: false)

      assert conn |> as(owner) |> get(~p"/api/servers/#{server.id}/billing") |> json_response(200) ==
               %{"data" => nil}
    end

    test "is for members", %{conn: conn, server: server} do
      assert conn
             |> as(insert_user("De fora"))
             |> get(~p"/api/servers/#{server.id}/billing")
             |> json_response(403)
    end
  end

  describe "POST /api/servers/:id/billing/checkout" do
    test "gives the owner the page to pay on", %{conn: conn, owner: owner, server: server} do
      data =
        conn
        |> as(owner)
        |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "yearly", seats: 10})
        |> json_response(201)
        |> Map.fetch!("data")

      assert data["url"] == "https://pay.test/" <> data["subscription"]["id"]

      assert %{
               "status" => "pending",
               "seats" => 10,
               "cycle" => "yearly",
               "amountCents" => 39_900,
               "mine" => true,
               "counts" => false
             } = data["subscription"]
    end

    test "takes the seats as text too (a form)", %{conn: conn, owner: owner, server: server} do
      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{
               cycle: "monthly",
               seats: "3"
             })
             |> json_response(201)
    end

    test "says how many seats are needed when there are too few", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "monthly", seats: 1})
             |> json_response(422) == %{"error" => "invalid_seats", "min" => 2, "max" => 5000}

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{
               cycle: "monthly",
               seats: "many"
             })
             |> json_response(422)

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "monthly"})
             |> json_response(422)
    end

    test "refuses a legacy server and a cycle that is not sold", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "weekly", seats: 2})
             |> json_response(422) == %{"error" => "no_price"}

      {:ok, _} = Plans.set_plan(server, "legacy")

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "monthly", seats: 2})
             |> json_response(422) == %{"error" => "legacy_server"}
    end

    test "is not there where nothing is sold", %{conn: conn, owner: owner, server: server} do
      put_env(Plans, billing: false)

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "monthly", seats: 2})
             |> json_response(404) == %{"error" => "billing_unavailable"}
    end

    test "says the provider is unavailable when it is", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      FakeProvider.fail(:unreachable)

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/checkout", %{cycle: "monthly", seats: 2})
             |> json_response(502) == %{"error" => "payment_provider_unavailable"}
    end
  end

  describe "POST /api/servers/:id/billing/subscriptions/:id/sync" do
    setup %{owner: owner, server: server} do
      {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})
      %{subscription: subscription}
    end

    test "confirms a payment with the provider and makes the server paid", %{
      conn: conn,
      owner: owner,
      server: server,
      subscription: subscription
    } do
      path = ~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}/sync"

      # Back from the checkout without having paid: still pending.
      assert %{"status" => "pending"} =
               conn |> as(owner) |> post(path) |> json_response(200) |> Map.fetch!("data")

      assert Servers.get_server(server.id).plan == "free"

      FakeProvider.pay(subscription.id)

      assert %{"status" => "active", "counts" => true} =
               conn |> as(owner) |> post(path) |> json_response(200) |> Map.fetch!("data")

      server = Servers.get_server(server.id)
      assert {server.plan, server.seats} == {"paid", 5}
    end

    test "is for whoever pays it and for the owner", %{
      conn: conn,
      member: member,
      server: server,
      subscription: subscription
    } do
      path = ~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}/sync"
      assert conn |> as(member) |> post(path) |> json_response(403)
    end

    test "only finds a subscription of that server", %{
      conn: conn,
      owner: owner,
      subscription: subscription
    } do
      {:ok, other} = Servers.create_server(owner, %{name: "Outra"})

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{other.id}/billing/subscriptions/#{subscription.id}/sync")
             |> json_response(404)

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{other.id}/billing/subscriptions/not-an-id/sync")
             |> json_response(404)
    end

    test "says the provider is unavailable when it is", %{
      conn: conn,
      owner: owner,
      server: server,
      subscription: subscription
    } do
      FakeProvider.fail(:unreachable)

      assert conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}/sync")
             |> json_response(502) == %{"error" => "payment_provider_unavailable"}
    end
  end
end
