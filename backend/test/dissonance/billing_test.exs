defmodule Dissonance.BillingTest do
  @moduledoc "Buying seats for a server (docs/hosting-plans.md, step 3), with a fake payment provider."

  # Not async: turns billing on and swaps the provider for the whole application.
  use Dissonance.DataCase, async: false

  alias Dissonance.Accounts.User
  alias Dissonance.{Billing, Plans, Servers}
  alias Dissonance.Billing.{FakeProvider, Price, Subscription}
  alias Dissonance.Servers.Server

  defp insert_user(name \\ "Pessoa") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "billing_#{n}@example.com",
      google_sub: "billing_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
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
    {:ok, _} = Servers.consume_invite(invite.code, user)
    user
  end

  defp reload(%Server{id: id}), do: Repo.get!(Server, id)
  defp reload(%Subscription{id: id}), do: Repo.get!(Subscription, id)

  # Buys and pays: the subscription comes back active.
  defp subscribe(server, owner, seats, cycle \\ "monthly") do
    {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: cycle, seats: seats})
    FakeProvider.pay(subscription.id)
    {:ok, subscription} = Billing.sync(subscription)
    subscription
  end

  setup do
    start_supervised!(FakeProvider)
    put_env(Plans, billing: true)
    put_env(:billing_provider, FakeProvider)
    put_env(:public_url, "https://chat.test")

    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    %{owner: owner, server: server}
  end

  describe "a rehearsal, and the terms" do
    test "payments are real unless the instance says it is rehearsing" do
      refute Billing.test_mode?()
      put_env(Billing, test_mode: true)
      assert Billing.test_mode?()
    end

    test "the terms are a web address the instance publishes, or nothing" do
      assert Billing.terms_url() == nil

      for {set, read} <- [
            {"https://exemplo.com/termos", "https://exemplo.com/termos"},
            {"  https://exemplo.com/termos  ", "https://exemplo.com/termos"},
            {"http://localhost:5173/termos", "http://localhost:5173/termos"},
            {"javascript:alert(1)", nil},
            {"exemplo.com/termos", nil},
            {"", nil},
            {nil, nil}
          ] do
        put_env(Billing, terms_url: set)
        assert Billing.terms_url() == read, inspect(set)
      end
    end

    test "nothing is wrong with the setup where hosting is not charged, or with a provider that says nothing" do
      # The fake provider has no opinion.
      assert Billing.setup_problem() == nil
      Application.put_env(:dissonance, Plans, billing: false)
      put_env(:billing_provider, Dissonance.Billing.Providers.AbacatePay)
      assert Billing.setup_problem() == nil
    end

    test "the provider's complaint is the instance's where hosting is charged" do
      put_env(:billing_provider, Dissonance.Billing.Providers.AbacatePay)
      put_env(Dissonance.Billing.Providers.AbacatePay, api_key: nil)
      assert Billing.setup_problem() =~ "ABACATEPAY_API_KEY is not set"
    end
  end

  describe "where nothing is sold" do
    test "with billing off there are no prices and no checkout", %{owner: owner, server: server} do
      put_env(Plans, billing: false)

      refute Billing.selling?()
      assert Billing.prices() == []

      assert Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1}) ==
               {:error, :unavailable}

      assert FakeProvider.checkouts() == []
    end

    test "nor without the provider's credentials", %{owner: owner, server: server} do
      FakeProvider.configure(false)

      refute Billing.selling?()
      assert Billing.prices() == []

      assert Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1}) ==
               {:error, :unavailable}
    end
  end

  describe "the catalog" do
    test "sells the prices in a currency the provider charges in" do
      assert Billing.selling?()

      assert Enum.map(Billing.prices(), &{&1.cycle, &1.currency, &1.amount_cents}) ==
               [{"monthly", "BRL", 490}, {"yearly", "BRL", 3990}]

      # The USD prices are in the catalog, waiting for a provider that charges in USD.
      assert Repo.aggregate(from(p in Price, where: p.currency == "USD" and p.active), :count) ==
               2
    end

    test "a price taken off sale is not sold" do
      Repo.update_all(from(p in Price, where: p.cycle == "yearly"), set: [active: false])
      assert Enum.map(Billing.prices(), & &1.cycle) == ["monthly"]
    end
  end

  describe "starting a purchase" do
    test "makes a pending subscription and its checkout at the provider", %{
      owner: owner,
      server: server
    } do
      assert {:ok, %Subscription{} = subscription} =
               Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})

      assert subscription.status == "pending"

      assert {subscription.seats, subscription.cycle, subscription.currency,
              subscription.amount_cents} == {5, "monthly", "BRL", 2450}

      assert subscription.provider == "fake"
      assert subscription.provider_checkout_id == "bill_" <> subscription.id
      assert subscription.checkout_url == "https://pay.test/" <> subscription.id
      assert subscription.payer_id == owner.id

      assert [checkout] = FakeProvider.checkouts()
      assert checkout.reference == subscription.id
      assert checkout.seats == 5
      assert checkout.product_id == "prod_monthly_490"
      # Back to the server in the web app; after paying, with the subscription to confirm.
      assert checkout.return_url == "https://chat.test/app/servers/#{server.id}"

      assert checkout.completion_url ==
               "https://chat.test/app/servers/#{server.id}?billing=#{subscription.id}"
    end

    test "nothing changes for the server until it is paid", %{owner: owner, server: server} do
      {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})

      assert {:ok, %{status: "pending"}} = Billing.sync(subscription)
      assert reload(server).plan == "free"
      assert Billing.seats(server.id) == 0
      assert Billing.list_subscriptions(server.id) == []
    end

    test "a failed renewal is retried over the price's grace period", %{
      owner: owner,
      server: server
    } do
      {:ok, _} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1})
      {:ok, _} = Billing.start_checkout(server, owner, %{cycle: "yearly", seats: 1})

      assert [yearly, monthly] = FakeProvider.checkouts()
      # 7 days: day 0, 2, 4 and 6. 30 days: day 0, 10, 20 and 30.
      assert {monthly.retries, monthly.retry_every_days} == {4, 2}
      assert {yearly.retries, yearly.retry_every_days} == {4, 10}
    end

    test "the provider's product is made once and remembered on the price", %{
      owner: owner,
      server: server
    } do
      {:ok, _} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1})
      {:ok, _} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 2})

      assert FakeProvider.products() == ["prod_monthly_490"]
      price = Repo.get_by!(Price, cycle: "monthly", currency: "BRL")
      assert {price.provider, price.provider_product_id} == {"fake", "prod_monthly_490"}
    end

    test "is for the owner while the server is not paid (supporters have their own tests)", %{
      server: server
    } do
      member = join(server)

      assert Billing.start_checkout(server, member, %{cycle: "monthly", seats: 2}) ==
               {:error, :owner_starts}
    end

    test "is not for a legacy server: it has no limits to lift", %{owner: owner, server: server} do
      {:ok, legacy} = Plans.set_plan(server, "legacy")

      assert Billing.start_checkout(legacy, owner, %{cycle: "monthly", seats: 1}) ==
               {:error, :legacy}
    end

    test "needs a seat for every member", %{owner: owner, server: server} do
      for _ <- 1..3, do: join(server)
      assert Billing.min_seats(server) == 4

      assert Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 3}) ==
               {:error, {:invalid_seats, 4, 5000}}

      assert {:ok, _} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 4})
    end

    test "refuses seats that are not a sensible number", %{owner: owner, server: server} do
      for seats <- [0, -1, 5001, nil, "3", 2.5] do
        assert {:error, {:invalid_seats, 1, 5000}} =
                 Billing.start_checkout(server, owner, %{cycle: "monthly", seats: seats})
      end
    end

    test "refuses a cycle or a currency that is not on sale", %{owner: owner, server: server} do
      assert Billing.start_checkout(server, owner, %{cycle: "weekly", seats: 1}) ==
               {:error, :no_price}

      assert Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1, currency: "USD"}) ==
               {:error, :no_price}
    end

    test "leaves nothing behind when the provider can't be reached", %{
      owner: owner,
      server: server
    } do
      FakeProvider.fail(:unreachable)

      assert Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1}) ==
               {:error, :unreachable}

      assert Repo.aggregate(Subscription, :count) == 0
    end

    test "nor when only the checkout fails, with the product already there", %{
      owner: owner,
      server: server
    } do
      {:ok, _} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1})
      FakeProvider.fail({:provider, "boom"})

      assert Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 2}) ==
               {:error, {:provider, "boom"}}

      assert [%{seats: 1}] = Repo.all(Subscription)
    end
  end

  describe "a paid subscription" do
    test "makes the server paid, with its seats", %{owner: owner, server: server} do
      until = ~U[2026-12-21 23:59:59Z]
      {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 25})
      FakeProvider.pay(subscription.id, until)

      assert {:ok, synced} = Billing.sync(subscription)
      assert synced.status == "active"
      assert synced.paid_until == until
      assert synced.provider_subscription_id == "subs_" <> subscription.id

      server = reload(server)
      assert {server.plan, server.seats} == {"paid", 25}
      assert Plans.limit(server, :members) == 25
      assert Billing.seats(server.id) == 25
    end

    test "is not believed until the provider says so", %{owner: owner, server: server} do
      {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 25})

      # Coming back from the checkout proves nothing.
      assert {:ok, %{status: "pending", provider_subscription_id: nil}} =
               Billing.sync(subscription)

      assert reload(server).plan == "free"
    end

    test "is read by the provider's own id from then on", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)

      # What our reference finds goes stale at the provider (AbacatePay's does after a cancel).
      FakeProvider.cancel_subscription(subscription.provider_subscription_id)
      assert {:ok, %{status: "cancelled"}} = Billing.sync(subscription)
    end

    test "more seats are another subscription, and they add up", %{owner: owner, server: server} do
      subscribe(server, owner, 20)
      subscribe(server, owner, 5, "yearly")

      assert Billing.seats(server.id) == 25
      assert reload(server).seats == 25

      # (Both were made in the same second: the list's order between them is not told.)
      assert server.id
             |> Billing.list_subscriptions()
             |> Enum.map(&{&1.seats, &1.cycle})
             |> Enum.sort() ==
               [{5, "yearly"}, {20, "monthly"}]
    end

    test "after it, a new purchase needs only the members it doesn't cover", %{
      owner: owner,
      server: server
    } do
      subscribe(server, owner, 3)
      for _ <- 1..2, do: join(reload(server))

      assert Billing.min_seats(server) == 1
    end

    test "syncing again changes nothing", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      before = reload(server)

      assert {:ok, again} = Billing.sync(subscription)
      assert again.status == "active"
      assert reload(server).updated_at == before.updated_at
    end
  end

  describe "a cancelled subscription" do
    test "keeps its seats until the end of the period already paid", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      FakeProvider.set(subscription.id, %{status: :cancelled})

      assert {:ok, cancelled} = Billing.sync(subscription)
      assert cancelled.status == "cancelled"
      assert cancelled.cancelled_at
      assert Billing.counts?(cancelled)
      assert {reload(server).plan, reload(server).seats} == {"paid", 5}
    end

    test "gives the server back to the free plan once that period is over", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)

      FakeProvider.set(subscription.id, %{
        status: :cancelled,
        paid_until: ~U[2020-01-01 00:00:00Z]
      })

      assert {:ok, cancelled} = Billing.sync(subscription)
      refute Billing.counts?(cancelled)
      assert Billing.seats(server.id) == 0
      assert {reload(server).plan, reload(server).seats} == {"free", 0}
    end

    test "leaves the other subscriptions' seats", %{owner: owner, server: server} do
      first = subscribe(server, owner, 20)
      subscribe(server, owner, 5)
      FakeProvider.set(first.id, %{status: :cancelled, paid_until: ~U[2020-01-01 00:00:00Z]})

      {:ok, _} = Billing.sync(first)
      assert {reload(server).plan, reload(server).seats} == {"paid", 5}
    end

    test "nobody is removed when the seats go", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 30)
      server = reload(server)
      for _ <- 1..24, do: join(server)

      FakeProvider.set(subscription.id, %{
        status: :cancelled,
        paid_until: ~U[2020-01-01 00:00:00Z]
      })

      {:ok, _} = Billing.sync(subscription)

      assert Plans.member_count(server.id) == 25
      assert reload(server).plan == "free"
    end
  end

  describe "the server's plan" do
    test "a legacy server stays legacy whatever its subscriptions say", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      {:ok, _} = Plans.set_plan(reload(server), "legacy")

      assert {:ok, _} = Billing.sync(subscription)
      assert reload(server).plan == "legacy"
    end

    test "applying to a server that is gone does nothing" do
      assert Billing.apply_to_server(Ecto.UUID.generate()) == :ok
      assert Billing.apply_to_server(nil) == :ok
    end

    test "a failure of the provider changes nothing", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      FakeProvider.fail({:provider, "boom"})

      assert Billing.sync(subscription) == {:error, {:provider, "boom"}}
      assert reload(subscription).status == "active"
      assert reload(server).plan == "paid"
    end
  end

  describe "deleting the server" do
    test "stops its subscriptions at the provider and ends them here", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      {:ok, unpaid} = Billing.start_checkout(reload(server), owner, %{cycle: "monthly", seats: 1})

      assert {:ok, _} = Servers.delete_server(reload(server))

      assert FakeProvider.cancelled() == [subscription.provider_subscription_id]
      # The rows stay, as a record of what was charged.
      assert %{status: "ended", server_id: nil} = reload(subscription)
      assert %{status: "ended"} = reload(unpaid)
    end

    test "still deletes the server when the provider can't be reached", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      FakeProvider.fail(:unreachable)

      assert {:ok, _} = Servers.delete_server(reload(server))
      assert reload(subscription).status == "ended"
    end

    test "asks nothing of the provider for a server nobody paid for", %{server: server} do
      assert {:ok, _} = Servers.delete_server(server)
      assert FakeProvider.cancelled() == []
    end
  end
end
