defmodule DissonanceWeb.BillingWebhookControllerTest do
  @moduledoc """
  The payment provider's events (docs/hosting-plans.md, section 7): checked, recorded once,
  and processed by reading the subscription at the provider.
  """

  # Not async: turns billing on and swaps the provider for the whole application.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts.User
  alias Dissonance.{Billing, Plans, Servers}
  alias Dissonance.Billing.{Event, FakeProvider, Webhooks}
  alias Dissonance.Billing.Providers.AbacatePay

  @path "/api/webhooks/abacatepay"

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "hook_#{n}@example.com",
      google_sub: "hook_sub_#{n}",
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

  # A webhook of the fake provider (its secret goes in `x-fake-secret`).
  defp fake(conn, body, secret \\ "fake-secret") do
    conn
    |> put_req_header("content-type", "application/json")
    |> put_req_header("x-fake-secret", secret)
    |> post(@path, Jason.encode!(body))
  end

  defp events, do: Repo.all(from(e in Event, order_by: e.inserted_at))

  setup do
    start_supervised!(FakeProvider)
    put_env(Plans, billing: true)
    put_env(:billing_provider, FakeProvider)

    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, subscription} = Billing.start_checkout(server, owner, %{cycle: "monthly", seats: 5})
    %{owner: owner, server: server, subscription: subscription}
  end

  describe "an event" do
    test "is recorded, and only reading the provider makes the server paid", %{
      conn: conn,
      server: server,
      subscription: subscription
    } do
      FakeProvider.pay(subscription.id)

      assert conn
             |> fake(%{id: "log_1", event: "subscription.completed", reference: subscription.id})
             |> response(200) == ""

      # Recorded, nothing done yet: the endpoint only answers.
      assert [
               %Event{
                 provider: "fake",
                 provider_event_id: "log_1",
                 type: "subscription.completed",
                 processed_at: nil
               }
             ] = events()

      assert Servers.get_server(server.id).plan == "free"

      assert Webhooks.process_due() == 1

      assert [%Event{outcome: "synced", processed_at: %DateTime{}, subscription_id: id}] =
               events()

      assert id == subscription.id
      server = Servers.get_server(server.id)
      assert {server.plan, server.seats} == {"paid", 5}
    end

    test "that says 'paid' changes nothing while the provider says otherwise", %{
      conn: conn,
      server: server,
      subscription: subscription
    } do
      # Nobody paid: whoever sent this, the provider is what counts.
      assert conn
             |> fake(%{id: "log_1", event: "subscription.completed", reference: subscription.id})
             |> response(200)

      assert Webhooks.process_due() == 1

      # Not settled: it will be asked again, and nothing was applied.
      assert [%Event{outcome: nil, processed_at: nil, attempts: 1}] = events()
      assert Servers.get_server(server.id).plan == "free"
      assert Repo.get!(Billing.Subscription, subscription.id).status == "pending"
    end

    test "waits for the provider's API to catch up with its own event", %{
      conn: conn,
      subscription: subscription
    } do
      FakeProvider.pay(subscription.id)
      {:ok, active} = Billing.sync(subscription)

      # The cancel's event arrives while "get subscription" still says active.
      assert conn
             |> fake(%{
               id: "log_2",
               event: "subscription.cancelled",
               subscription: active.provider_subscription_id
             })
             |> response(200)

      assert Webhooks.process_due() == 1

      assert [%Event{outcome: nil, attempts: 1} = waiting] = events()
      assert Repo.get!(Billing.Subscription, subscription.id).status == "active"

      # A while later it has caught up.
      FakeProvider.set(subscription.id, %{status: :cancelled})
      assert %Event{outcome: "synced"} = Webhooks.process(waiting)
      assert Repo.get!(Billing.Subscription, subscription.id).status == "cancelled"
    end

    test "a renewal is settled when the subscription is paid well ahead", %{
      conn: conn,
      subscription: subscription
    } do
      # Paid until the end of today: the day the renewal is charged.
      today = DateTime.utc_now() |> DateTime.to_date() |> DateTime.new!(~T[23:59:59], "Etc/UTC")
      FakeProvider.pay(subscription.id, today)
      {:ok, active} = Billing.sync(subscription)

      assert conn
             |> fake(%{
               id: "log_3",
               event: "subscription.renewed",
               subscription: active.provider_subscription_id
             })
             |> response(200)

      assert Webhooks.process_due() == 1
      assert [%Event{outcome: nil, attempts: 1} = waiting] = events()

      next = DateTime.add(today, 30 * 86_400, :second)
      FakeProvider.set(subscription.id, %{paid_until: next})

      assert %Event{outcome: "synced"} = Webhooks.process(waiting)
      assert Repo.get!(Billing.Subscription, subscription.id).paid_until == next
    end

    test "that the provider never agrees with ends as unconfirmed", %{
      conn: conn,
      subscription: subscription
    } do
      assert conn
             |> fake(%{id: "log_1", event: "subscription.completed", reference: subscription.id})
             |> response(200)

      [event] = events()
      final = Enum.reduce(1..10, event, fn _, e -> Webhooks.process(e) end)

      assert %Event{outcome: "unconfirmed", attempts: 10, processed_at: %DateTime{}} = final
      assert Repo.get!(Billing.Subscription, subscription.id).status == "pending"
    end

    test "other kinds of event announce nothing to wait for", %{
      conn: conn,
      subscription: subscription
    } do
      FakeProvider.pay(subscription.id)

      assert conn
             |> fake(%{
               id: "log_4",
               event: "subscription.payment_failed",
               reference: subscription.id
             })
             |> response(200)

      assert conn
             |> fake(%{id: "log_5", event: "checkout.completed", reference: subscription.id})
             |> response(200)

      assert Webhooks.process_due() == 2

      assert [%Event{outcome: "synced"}, %Event{outcome: "synced"}] = events()
    end

    test "sent again is answered and not processed twice", %{
      conn: conn,
      subscription: subscription
    } do
      FakeProvider.pay(subscription.id)
      event = %{id: "log_1", event: "subscription.completed", reference: subscription.id}

      assert conn |> fake(event) |> response(200)
      assert Webhooks.process_due() == 1
      assert conn |> fake(event) |> response(200)

      assert [%Event{outcome: "synced"}] = events()
      assert Webhooks.process_due() == 0
    end

    test "finds the subscription by the provider's id once we know it", %{
      conn: conn,
      server: server,
      subscription: subscription
    } do
      FakeProvider.pay(subscription.id)
      {:ok, active} = Billing.sync(subscription)

      FakeProvider.set(subscription.id, %{
        status: :cancelled,
        paid_until: ~U[2020-01-01 00:00:00Z]
      })

      assert conn
             |> fake(%{
               id: "log_2",
               event: "subscription.cancelled",
               subscription: active.provider_subscription_id
             })
             |> response(200)

      assert Webhooks.process_due() == 1

      assert Repo.get!(Billing.Subscription, subscription.id).status == "cancelled"
      assert Servers.get_server(server.id).plan == "free"
    end

    test "out of order ends in the same place", %{
      conn: conn,
      server: server,
      subscription: subscription
    } do
      FakeProvider.pay(subscription.id)

      FakeProvider.set(subscription.id, %{
        status: :cancelled,
        paid_until: ~U[2020-01-01 00:00:00Z]
      })

      # The cancel arrives before the payment's event.
      assert conn
             |> fake(%{id: "log_2", event: "subscription.cancelled", reference: subscription.id})
             |> response(200)

      assert conn
             |> fake(%{id: "log_1", event: "subscription.completed", reference: subscription.id})
             |> response(200)

      assert Webhooks.process_due() == 2

      assert Repo.get!(Billing.Subscription, subscription.id).status == "cancelled"
      assert Servers.get_server(server.id).plan == "free"
    end

    test "about nothing of ours is recorded and ignored", %{conn: conn} do
      assert conn
             |> fake(%{
               id: "log_9",
               event: "checkout.completed",
               reference: "somebody-elses-order"
             })
             |> response(200)

      assert conn |> fake(%{id: "log_10", event: "payout.completed"}) |> response(200)
      assert Webhooks.process_due() == 2

      assert [%Event{outcome: "ignored", subscription_id: nil}, %Event{outcome: "ignored"}] =
               events()
    end

    test "is tried again later when the provider can't be asked, with longer waits", %{
      conn: conn,
      subscription: subscription
    } do
      FakeProvider.pay(subscription.id)

      assert conn
             |> fake(%{id: "log_1", event: "subscription.completed", reference: subscription.id})
             |> response(200)

      FakeProvider.fail(:unreachable)
      assert Webhooks.process_due() == 1

      assert [%Event{outcome: nil, processed_at: nil, attempts: 1} = waiting] = events()
      assert DateTime.diff(waiting.next_attempt_at, DateTime.utc_now()) in 25..30
      # Not due yet.
      assert Webhooks.process_due() == 0

      FakeProvider.fail(nil)
      assert %Event{outcome: "synced", attempts: 1} = Webhooks.process(waiting)
    end

    test "is given up on after ten tries", %{conn: conn, subscription: subscription} do
      assert conn
             |> fake(%{id: "log_1", event: "subscription.renewed", reference: subscription.id})
             |> response(200)

      FakeProvider.fail(:unreachable)

      [event] = events()
      final = Enum.reduce(1..10, event, fn _, e -> Webhooks.process(e) end)

      assert %Event{outcome: "failed", attempts: 10, processed_at: %DateTime{}} = final
      assert Webhooks.process_due() == 0
    end
  end

  describe "a request that is not the provider's" do
    test "is rejected and nothing is recorded", %{conn: conn, subscription: subscription} do
      body = %{id: "log_1", event: "subscription.completed", reference: subscription.id}

      assert conn |> fake(body, "wrong") |> response(401) == ""

      assert conn
             |> put_req_header("content-type", "application/json")
             |> post(@path, Jason.encode!(body))
             |> response(401)

      assert events() == []
    end

    test "with a body that is not an event is refused", %{conn: conn} do
      assert conn |> fake(%{hello: "world"}) |> response(400)
      assert events() == []
    end
  end

  describe "where nothing is sold" do
    test "the endpoint is not there", %{conn: conn, subscription: subscription} do
      put_env(Plans, billing: false)

      assert conn
             |> fake(%{id: "log_1", event: "subscription.completed", reference: subscription.id})
             |> response(404)

      assert events() == []
    end
  end

  describe "AbacatePay's own check" do
    # The body and headers as their documentation shows them.
    @secret "0123456789abcdef0123456789abcdef"

    setup %{subscription: subscription} do
      put_env(:billing_provider, AbacatePay)
      put_env(AbacatePay, api_key: "abc_dev_test", webhook_secret: @secret)
      # A test key sells (and takes webhooks) only in a rehearsal.
      put_env(Dissonance.Billing, test_mode: true)

      raw =
        Jason.encode!(%{
          id: "log_taQArRTApemxwcbw5EJeF3hS",
          event: "subscription.completed",
          apiVersion: 2,
          devMode: true,
          data: %{
            subscription: %{
              id: "subs_tAFqDWBhcEYTjQh2K0ZYDHau",
              amount: 2450,
              status: "ACTIVE",
              frequency: "MONTHLY"
            },
            customer: %{
              id: "cust_aB3d",
              name: "Maria Santos",
              email: "maria@exemplo.com",
              taxId: "529.***.247-**"
            },
            checkout: %{
              id: "bill_Nm8b",
              externalId: subscription.id,
              status: "PAID",
              frequency: "SUBSCRIPTION"
            },
            payment: %{id: "card_Jh7g", externalId: subscription.id, status: "APPROVED"}
          }
        })

      %{raw: raw}
    end

    defp abacate(conn, raw, headers) do
      Enum.reduce(headers, put_req_header(conn, "content-type", "application/json"), fn {name,
                                                                                         value},
                                                                                        conn ->
        put_req_header(conn, name, value)
      end)
      |> post(@path, raw)
    end

    test "accepts their secret and their signature of the exact body", %{
      conn: conn,
      raw: raw,
      subscription: subscription
    } do
      headers = [
        {"x-webhook-secret", @secret},
        {"x-webhook-signature", AbacatePay.signature_of(raw)}
      ]

      assert conn |> abacate(raw, headers) |> response(200)

      assert [event] = events()
      assert event.provider == "abacatepay"
      assert event.provider_event_id == "log_taQArRTApemxwcbw5EJeF3hS"
      assert event.type == "subscription.completed"
      assert event.reference == subscription.id
      assert event.provider_subscription_id == "subs_tAFqDWBhcEYTjQh2K0ZYDHau"
    end

    test "keeps nothing about the payer", %{conn: conn, raw: raw} do
      assert conn
             |> abacate(raw, [
               {"x-webhook-secret", @secret},
               {"x-webhook-signature", AbacatePay.signature_of(raw)}
             ])
             |> response(200)

      stored = Repo.one!(from(e in "billing_events", select: fragment("row_to_json(?)::text", e)))
      refute stored =~ "Maria"
      refute stored =~ "maria@exemplo.com"
      refute stored =~ "529.***.247"
    end

    test "takes the secret from the address too", %{conn: conn, raw: raw} do
      conn =
        conn
        |> put_req_header("content-type", "application/json")
        |> put_req_header("x-webhook-signature", AbacatePay.signature_of(raw))

      assert conn |> post(@path <> "?webhookSecret=" <> @secret, raw) |> response(200)
      assert [_] = events()
    end

    test "rejects a wrong secret, a missing one, and a body changed on the way", %{
      conn: conn,
      raw: raw
    } do
      signature = AbacatePay.signature_of(raw)

      assert conn
             |> abacate(raw, [
               {"x-webhook-secret", "not-the-secret"},
               {"x-webhook-signature", signature}
             ])
             |> response(401)

      assert conn |> abacate(raw, [{"x-webhook-signature", signature}]) |> response(401)

      changed = String.replace(raw, "ACTIVE", "ACTIVE ")

      assert conn
             |> abacate(changed, [
               {"x-webhook-secret", @secret},
               {"x-webhook-signature", signature}
             ])
             |> response(401)

      assert events() == []
    end

    test "the signature is the documented one: base64 of an HMAC-SHA256 with their constant" do
      # Computed apart, with Python's hmac, for the body "{}".
      assert AbacatePay.signature_of("{}") == "GevDbnnfkdqn9LrDU2QzlgY0OG24MXRRyHPP9MAj9C8="
    end

    test "is not there without a secret configured", %{conn: conn, raw: raw} do
      put_env(AbacatePay, api_key: "abc_dev_test", webhook_secret: nil)
      put_env(Dissonance.Billing, test_mode: true)
      assert conn |> abacate(raw, [{"x-webhook-secret", @secret}]) |> response(404)
    end
  end
end
