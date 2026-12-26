defmodule Dissonance.BillingLifeTest do
  @moduledoc """
  The life of a subscription (docs/hosting-plans.md, section 6): cancelling, the end of
  the paid period, catching up with the provider, and refunds.
  """

  # Not async: turns billing on and swaps the provider for the whole application.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Billing, Plans, Servers}
  alias Dissonance.Billing.{Event, FakeProvider, Subscription, Webhooks}
  alias Dissonance.Billing.Providers.AbacatePay
  alias Dissonance.Servers.Server

  defp insert_user(name \\ "Pessoa") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "life_#{n}@example.com",
      google_sub: "life_sub_#{n}",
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
    {:ok, _} = Servers.consume_invite(invite.code, user)
    user
  end

  defp reload(%Server{id: id}), do: Repo.get!(Server, id)
  defp reload(%Subscription{id: id}), do: Repo.get!(Subscription, id)

  defp subscribe(
         server,
         owner,
         seats,
         paid_until \\ DateTime.add(DateTime.utc_now(), 30 * 86_400, :second)
       ) do
    {:ok, subscription} =
      Billing.start_checkout(reload(server), owner, %{cycle: "monthly", seats: seats})

    FakeProvider.pay(subscription.id, paid_until)
    {:ok, subscription} = Billing.sync(subscription)
    subscription
  end

  # As if it had been made, or asked about, that long ago.
  defp age(subscription, fields) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    set =
      Enum.map(fields, fn
        {:inserted, seconds} ->
          {:inserted_at, now |> DateTime.add(-seconds, :second) |> DateTime.to_naive()}

        {:synced, nil} ->
          {:synced_at, nil}

        {:synced, seconds} ->
          {:synced_at, DateTime.add(now, -seconds, :second)}

        {:paid_until, seconds} ->
          {:paid_until, DateTime.add(now, seconds, :second)}
      end)

    Repo.update_all(from(s in Subscription, where: s.id == ^subscription.id), set: set)
    reload(subscription)
  end

  @hour 3_600
  @day 86_400

  setup do
    start_supervised!(FakeProvider)
    put_env(Plans, billing: true)
    put_env(:billing_provider, FakeProvider)

    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    %{owner: owner, server: server}
  end

  describe "cancelling" do
    test "stops the renewal at the provider and keeps the seats until the end of the paid period",
         %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)

      assert {:ok, cancelled} = Billing.cancel(subscription, owner)
      assert cancelled.status == "cancelled"
      assert cancelled.cancelled_at
      assert cancelled.paid_until == subscription.paid_until
      assert FakeProvider.cancelled() == [subscription.provider_subscription_id]

      assert Billing.counts?(cancelled)
      assert {reload(server).plan, reload(server).seats} == {"paid", 5}
    end

    test "is for whoever pays, not even for the owner of the server", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)

      {:ok, _} =
        Servers.transfer_ownership(reload(server), join(reload(server), insert_user("Nova dona")))

      new_owner = Repo.get!(User, reload(server).owner_id)

      assert Billing.cancel(subscription, new_owner) == {:error, :forbidden}
      assert reload(subscription).status == "active"
      assert FakeProvider.cancelled() == []

      # The former owner still pays, and still can stop.
      assert {:ok, %{status: "cancelled"}} = Billing.cancel(subscription, owner)
    end

    test "is refused for a subscription that is not running", %{owner: owner, server: server} do
      {:ok, unpaid} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 1})
      assert Billing.cancel(unpaid, owner) == {:error, :not_active}

      subscription = subscribe(server, owner, 5)
      {:ok, cancelled} = Billing.cancel(subscription, owner)
      assert Billing.cancel(cancelled, owner) == {:error, :not_active}
      assert length(FakeProvider.cancelled()) == 1
    end

    test "changes nothing when the provider can't be reached", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      FakeProvider.fail(:unreachable)

      assert Billing.cancel(subscription, owner) == {:error, :unreachable}
      assert reload(subscription).status == "active"
    end

    test "is not undone by a provider that still says active for a while", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      {:ok, cancelled} = Billing.cancel(subscription, owner)

      # Its answer lags behind the cancel (AbacatePay's does, for about two minutes).
      FakeProvider.set(subscription.id, %{status: :active})
      assert {:ok, %{status: "cancelled"}} = Billing.sync(cancelled)
    end
  end

  describe "the end of the paid period" do
    test "ends a cancelled subscription and gives the server back to the free plan", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      {:ok, cancelled} = Billing.cancel(subscription, owner)

      # Still paid for.
      assert Billing.expire_due() == 0
      assert reload(server).plan == "paid"

      age(cancelled, paid_until: -60)
      assert Billing.expire_due() == 1

      assert reload(subscription).status == "ended"
      assert {reload(server).plan, reload(server).seats} == {"free", 0}
      assert Billing.expire_due() == 0
    end

    test "leaves the seats of the server's other subscriptions", %{owner: owner, server: server} do
      first = subscribe(server, owner, 20)
      subscribe(server, owner, 5)
      {:ok, cancelled} = Billing.cancel(first, owner)
      age(cancelled, paid_until: -60)

      assert Billing.expire_due() == 1
      assert {reload(server).plan, reload(server).seats} == {"paid", 5}
    end

    test "removes nobody and deletes nothing", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 30)
      for _ <- 1..24, do: join(reload(server))
      {:ok, cancelled} = Billing.cancel(subscription, owner)
      age(cancelled, paid_until: -60)

      assert Billing.expire_due() == 1
      assert Plans.member_count(server.id) == 25
      # Free again: nobody new comes in.
      assert {:error, {:plan_limit, :members, 10}} =
               Servers.consume_invite(
                 elem(Servers.create_invite(reload(server), owner), 1).code,
                 insert_user()
               )
    end

    test "an active subscription past its paid period stays: the provider is retrying", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      age(subscription, paid_until: -3 * @day)

      assert Billing.expire_due() == 0
      assert reload(subscription).status == "active"
      assert reload(server).plan == "paid"
    end
  end

  describe "the grace period" do
    test "ends when the provider gives up on the charge: the server falls back to free", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      late = age(subscription, paid_until: -8 * @day, synced: 2 * @hour)

      # The retries ran out: the provider cancelled it, with nothing more paid.
      FakeProvider.set(subscription.id, %{status: :cancelled, paid_until: late.paid_until})

      assert Billing.reconcile_due() == 1
      assert reload(subscription).status == "cancelled"
      assert reload(server).plan == "free"

      assert Billing.expire_due() == 1
      assert reload(subscription).status == "ended"
    end

    test "ends well when a retry is paid: the next period is known", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      age(subscription, paid_until: -2 * @day, synced: 2 * @hour)

      next = DateTime.utc_now() |> DateTime.add(28 * @day, :second) |> DateTime.truncate(:second)
      FakeProvider.set(subscription.id, %{paid_until: next})

      assert Billing.reconcile_due() == 1
      assert reload(subscription).paid_until == next
      assert reload(server).plan == "paid"
    end
  end

  describe "catching up with the provider" do
    test "asks about an active subscription once a day", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      assert Billing.reconcile_due() == 0

      age(subscription, synced: 23 * @hour)
      assert Billing.reconcile_due() == 0

      age(subscription, synced: 25 * @hour)
      assert Billing.reconcile_due() == 1
      # Asked: not again right away.
      assert Billing.reconcile_due() == 0
    end

    test "asks every hour when a renewal is due", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      age(subscription, paid_until: 12 * @hour, synced: 30 * 60)
      assert Billing.reconcile_due() == 0

      age(subscription, paid_until: 12 * @hour, synced: 2 * @hour)
      assert Billing.reconcile_due() == 1
    end

    test "learns of a renewal no webhook told it about", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      age(subscription, paid_until: -@hour, synced: 2 * @hour)

      next = DateTime.utc_now() |> DateTime.add(30 * @day, :second) |> DateTime.truncate(:second)
      FakeProvider.set(subscription.id, %{paid_until: next})

      assert Billing.reconcile_due() == 1
      assert reload(subscription).paid_until == next
    end

    test "finds a checkout paid late, when the return to the app never happened", %{
      owner: owner,
      server: server
    } do
      {:ok, unpaid} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})

      # The payer may still be on the checkout page.
      assert Billing.reconcile_due() == 0

      age(unpaid, inserted: @hour)
      assert Billing.reconcile_due() == 1
      assert reload(unpaid).status == "pending"
      # Nothing yet: asked again in six hours, not at every run.
      assert Billing.reconcile_due() == 0

      FakeProvider.pay(unpaid.id)
      age(unpaid, inserted: 8 * @hour, synced: 7 * @hour)
      assert Billing.reconcile_due() == 1

      assert reload(unpaid).status == "active"
      assert {reload(server).plan, reload(server).seats} == {"paid", 5}
    end

    test "stops asking about a checkout nobody paid after a week", %{owner: owner, server: server} do
      {:ok, unpaid} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})
      age(unpaid, inserted: 8 * @day, synced: nil)

      assert Billing.reconcile_due() == 0
      # A webhook would still find it: the row is kept.
      assert reload(unpaid).status == "pending"
    end

    test "leaves alone what is cancelled or over", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      {:ok, cancelled} = Billing.cancel(subscription, owner)
      age(cancelled, synced: 30 * @day)

      assert Billing.reconcile_due() == 0
    end

    test "asks again at the next run when the provider can't be reached", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      age(subscription, synced: 25 * @hour)
      FakeProvider.fail(:unreachable)

      assert Billing.reconcile_due() == 1
      assert Billing.reconcile_due() == 1

      FakeProvider.fail(nil)
      assert Billing.reconcile_due() == 1
      assert Billing.reconcile_due() == 0
    end

    test "takes the longest unasked first, a few at a time", %{owner: owner, server: server} do
      older = subscribe(server, owner, 1) |> age(synced: 3 * @day)
      newer = subscribe(server, owner, 1) |> age(synced: 2 * @day)

      assert Billing.reconcile_due(1) == 1
      assert DateTime.diff(DateTime.utc_now(), reload(older).synced_at) < 60
      assert DateTime.diff(DateTime.utc_now(), reload(newer).synced_at) > @day
    end
  end

  describe "a refund or a dispute" do
    defp hook(conn, body) do
      conn
      |> put_req_header("content-type", "application/json")
      |> put_req_header("x-fake-secret", "fake-secret")
      |> post("/api/webhooks/abacatepay", Jason.encode!(body))
    end

    test "ends the subscription at once, there and here", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      FakeProvider.set_checkout(subscription.id, :refunded)

      assert {:ok, ended} = Billing.refund_check(subscription)
      assert ended.status == "ended"
      assert FakeProvider.cancelled() == [subscription.provider_subscription_id]
      assert {reload(server).plan, reload(server).seats} == {"free", 0}
    end

    test "is not believed until the provider shows it", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)

      assert {:ok, %{status: "active"}} = Billing.refund_check(subscription)
      assert reload(server).plan == "paid"
      assert FakeProvider.cancelled() == []
    end

    test "arrives as an event, for a refund and for a dispute", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      for {type, state, n} <- [
            {"checkout.refunded", :refunded, 1},
            {"checkout.disputed", :disputed, 2},
            {"checkout.lost", :disputed, 3}
          ] do
        subscription = subscribe(server, owner, 2)
        FakeProvider.set_checkout(subscription.id, state)

        assert conn
               |> hook(%{id: "log_refund_#{n}", event: type, reference: subscription.id})
               |> response(200)

        assert Webhooks.process_due() == 1

        assert reload(subscription).status == "ended"
        assert Repo.get_by!(Event, provider_event_id: "log_refund_#{n}").outcome == "synced"
      end

      assert reload(server).plan == "free"
    end

    test "that the provider's API does not show yet is asked about again", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)

      assert conn
             |> hook(%{id: "log_refund", event: "checkout.refunded", reference: subscription.id})
             |> response(200)

      assert Webhooks.process_due() == 1

      event = Repo.get_by!(Event, provider_event_id: "log_refund")
      assert {event.outcome, event.attempts} == {nil, 1}
      assert reload(subscription).status == "active"

      FakeProvider.set_checkout(subscription.id, :refunded)
      assert %Event{outcome: "synced"} = Webhooks.process(event)
      assert reload(subscription).status == "ended"
    end

    test "of a subscription already over changes nothing", %{owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      {:ok, cancelled} = Billing.cancel(subscription, owner)
      age(cancelled, paid_until: -60)
      Billing.expire_due()
      FakeProvider.set_checkout(subscription.id, :refunded)

      assert {:ok, %{status: "ended"}} = Billing.refund_check(reload(subscription))
      assert length(FakeProvider.cancelled()) == 1
    end

    test "keeps the subscription when the provider can't be told to stop", %{
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      FakeProvider.set_checkout(subscription.id, :refunded)
      FakeProvider.fail({:provider, "boom"})

      assert Billing.refund_check(subscription) == {:error, {:provider, "boom"}}
      assert reload(subscription).status == "active"
    end
  end

  describe "DELETE /api/servers/:id/billing/subscriptions/:id" do
    test "lets the payer stop the renewal", %{conn: conn, owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)

      data =
        conn
        |> as(owner)
        |> delete(~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}")
        |> json_response(200)
        |> Map.fetch!("data")

      assert %{"status" => "cancelled", "counts" => true, "seats" => 5} = data
      assert data["cancelledAt"]
      assert reload(server).plan == "paid"
    end

    test "refuses anyone else", %{conn: conn, owner: owner, server: server} do
      subscription = subscribe(server, owner, 5)
      member = join(reload(server))

      assert conn
             |> as(member)
             |> delete(~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}")
             |> json_response(403)

      assert reload(subscription).status == "active"
    end

    test "says so when it is not running, not of that server, or the provider is down", %{
      conn: conn,
      owner: owner,
      server: server
    } do
      subscription = subscribe(server, owner, 5)
      {:ok, other} = Servers.create_server(owner, %{name: "Outra"})

      assert conn
             |> as(owner)
             |> delete(~p"/api/servers/#{other.id}/billing/subscriptions/#{subscription.id}")
             |> json_response(404)

      FakeProvider.fail(:unreachable)

      assert conn
             |> as(owner)
             |> delete(~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}")
             |> json_response(502) == %{"error" => "payment_provider_unavailable"}

      FakeProvider.fail(nil)

      assert conn
             |> as(owner)
             |> delete(~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}")
             |> json_response(200)

      assert conn
             |> as(owner)
             |> delete(~p"/api/servers/#{server.id}/billing/subscriptions/#{subscription.id}")
             |> json_response(422) == %{"error" => "subscription_not_active"}
    end
  end

  describe "AbacatePay's checkout" do
    setup do
      put_env(AbacatePay, api_key: "abc_dev_test")
      put_env(:abacatepay_http, plug: {Req.Test, AbacatePay})
      :ok
    end

    defp checkout_says(status) do
      me = self()

      Req.Test.stub(AbacatePay, fn conn ->
        send(me, {:asked, conn.request_path, URI.decode_query(conn.query_string)})

        Req.Test.json(conn, %{
          "success" => true,
          "data" => %{"id" => "bill_x", "status" => status},
          "error" => nil
        })
      end)
    end

    test "is read by our reference, and its state told apart" do
      for {theirs, ours} <- [
            {"PAID", :paid},
            {"REFUNDED", :refunded},
            {"UNDER_DISPUTE", :disputed},
            {"PENDING", :pending},
            {"EXPIRED", :pending},
            {"SOMETHING_NEW", :pending}
          ] do
        checkout_says(theirs)
        assert AbacatePay.get_checkout("our-id") == {:ok, %{status: ours}}
        assert_received {:asked, "/v2/subscriptions/checkouts/get", %{"externalId" => "our-id"}}
      end
    end
  end
end
