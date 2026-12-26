defmodule Dissonance.Billing.Providers.AbacatePayTest do
  @moduledoc """
  The AbacatePay provider against a stand-in for their API. The shapes here are the ones
  their test mode answered with on 2026-11-21.
  """

  # Not async: the key and the HTTP stand-in are application-wide.
  use ExUnit.Case, async: false

  alias Dissonance.Billing.Price
  alias Dissonance.Billing.Providers.AbacatePay

  @monthly %Price{cycle: "monthly", currency: "BRL", amount_cents: 490, label: "Dissonance: vaga de servidor (mensal)", grace_days: 7}

  setup do
    before = Application.get_env(:dissonance, AbacatePay)
    billing = Application.get_env(:dissonance, Dissonance.Billing)
    Application.put_env(:dissonance, AbacatePay, api_key: "abc_dev_test")
    # A test key sells only in a rehearsal (BILLING=test).
    Application.put_env(:dissonance, Dissonance.Billing, test_mode: true)
    Application.put_env(:dissonance, :abacatepay_http, plug: {Req.Test, AbacatePay})

    on_exit(fn ->
      if before, do: Application.put_env(:dissonance, AbacatePay, before), else: Application.delete_env(:dissonance, AbacatePay)
      if billing, do: Application.put_env(:dissonance, Dissonance.Billing, billing), else: Application.delete_env(:dissonance, Dissonance.Billing)
      Application.delete_env(:dissonance, :abacatepay_http)
    end)

    :ok
  end

  # Answers each request with `answer.(method, path, query, body)`, and tells the test.
  defp api(answer) do
    me = self()

    Req.Test.stub(AbacatePay, fn conn ->
      {:ok, raw, conn} = Plug.Conn.read_body(conn)
      body = if raw == "", do: nil, else: Jason.decode!(raw)
      query = URI.decode_query(conn.query_string)
      send(me, {:api, conn.method, conn.request_path, query, body, Plug.Conn.get_req_header(conn, "authorization")})

      {status, json} = answer.(conn.method, conn.request_path, query, body)
      conn |> Plug.Conn.put_status(status) |> Req.Test.json(json)
    end)
  end

  defp ok(data), do: {200, %{"success" => true, "data" => data, "error" => nil}}
  defp refused(message), do: {400, %{"success" => false, "data" => nil, "error" => message}}

  defp product(overrides \\ %{}) do
    Map.merge(
      %{"id" => "prod_ACE6", "externalId" => "dissonance-seat-monthly-490", "price" => 490, "currency" => "BRL", "cycle" => "MONTHLY", "status" => "ACTIVE"},
      overrides
    )
  end

  defp subscription(overrides \\ %{}) do
    Map.merge(
      %{
        "id" => "subs_CQBU",
        "checkoutId" => "bill_4Gxy",
        "amount" => 1470,
        "status" => "ACTIVE",
        "method" => "CARD",
        "currentPeriodStart" => "2026-11-21",
        "currentPeriodEnd" => "2026-12-21",
        "nextChargeAt" => "2026-12-21"
      },
      overrides
    )
  end

  describe "configuration" do
    test "is configured with a key, charges in BRL, and is called abacatepay" do
      assert AbacatePay.configured?()
      assert AbacatePay.currencies() == ["BRL"]
      assert AbacatePay.name() == "abacatepay"

      Application.put_env(:dissonance, AbacatePay, api_key: nil)
      refute AbacatePay.configured?()
      Application.put_env(:dissonance, AbacatePay, api_key: "")
      refute AbacatePay.configured?()
    end

    test "a test key sells only in a rehearsal, and a live key only outside one" do
      mode = fn test? -> Application.put_env(:dissonance, Dissonance.Billing, test_mode: test?) end
      key = fn key -> Application.put_env(:dissonance, AbacatePay, api_key: key, webhook_secret: String.duplicate("s", 32)) end

      # (key, BILLING=test?) -> sells?
      for {the_key, test?, sells?} <- [
            {"abc_dev_test", true, true},
            {"abc_dev_test", false, false},
            {"abc_live_real", false, true},
            {"abc_live_real", true, false}
          ] do
        key.(the_key)
        mode.(test?)
        assert AbacatePay.configured?() == sells?, "#{the_key} with test mode #{test?}"
      end
    end

    test "says what is wrong with the setup, for the operator's log" do
      set = fn key, secret, test? ->
        Application.put_env(:dissonance, AbacatePay, api_key: key, webhook_secret: secret)
        Application.put_env(:dissonance, Dissonance.Billing, test_mode: test?)
      end

      secret = String.duplicate("s", 32)

      set.(nil, secret, false)
      assert AbacatePay.problem() =~ "ABACATEPAY_API_KEY is not set"

      set.("abc_dev_test", secret, false)
      assert AbacatePay.problem() =~ "test key"
      assert AbacatePay.problem() =~ "BILLING=test to rehearse"

      set.("abc_live_real", secret, true)
      assert AbacatePay.problem() =~ "never charges real money"

      set.("abc_live_real", nil, false)
      assert AbacatePay.problem() =~ "ABACATEPAY_WEBHOOK_SECRET is not set"

      set.("abc_live_real", secret, false)
      assert AbacatePay.problem() == nil
      set.("abc_dev_test", secret, true)
      assert AbacatePay.problem() == nil
      # The key itself is never in what is logged.
      set.("abc_dev_supersecret", secret, false)
      refute AbacatePay.problem() =~ "supersecret"
    end
  end

  describe "a price's product" do
    test "is found by a reference that carries the cycle and the amount" do
      api(fn "GET", "/v2/products/get", _, _ -> ok(product()) end)

      assert AbacatePay.ensure_product(@monthly) == {:ok, "prod_ACE6"}
      assert_received {:api, "GET", "/v2/products/get", %{"externalId" => "dissonance-seat-monthly-490"}, nil, ["Bearer abc_dev_test"]}
      refute_received {:api, "POST", _, _, _, _}
    end

    test "is created the first time, with the price's label, amount and cycle" do
      api(fn
        "GET", "/v2/products/get", _, _ -> refused("Product not found")
        "POST", "/v2/products/create", _, _ -> ok(product())
      end)

      assert AbacatePay.ensure_product(@monthly) == {:ok, "prod_ACE6"}

      assert_received {:api, "POST", "/v2/products/create", _, body, ["Bearer abc_dev_test"]}

      assert body == %{
               "externalId" => "dissonance-seat-monthly-490",
               "name" => "Dissonance: vaga de servidor (mensal)",
               "price" => 490,
               "currency" => "BRL",
               "cycle" => "MONTHLY"
             }
    end

    test "a yearly price is their ANNUALLY cycle" do
      yearly = %{@monthly | cycle: "yearly", amount_cents: 3990}

      api(fn
        "GET", _, _, _ -> refused("Product not found")
        "POST", _, _, _ -> ok(product(%{"id" => "prod_zxtY", "price" => 3990, "cycle" => "ANNUALLY"}))
      end)

      assert AbacatePay.ensure_product(yearly) == {:ok, "prod_zxtY"}
      assert_received {:api, "POST", _, _, %{"externalId" => "dissonance-seat-yearly-3990", "cycle" => "ANNUALLY", "price" => 3990}, _}
    end

    test "that charges something else under our reference is never used" do
      api(fn "GET", _, _, _ -> ok(product(%{"price" => 49})) end)
      assert {:error, {:provider, message}} = AbacatePay.ensure_product(@monthly)
      assert message =~ "charges something else"

      api(fn "GET", _, _, _ -> ok(product(%{"cycle" => "ANNUALLY"})) end)
      assert {:error, {:provider, _}} = AbacatePay.ensure_product(@monthly)
    end
  end

  describe "a checkout" do
    test "is a subscription checkout for one product and the seats" do
      api(fn "POST", "/v2/subscriptions/create", _, _ ->
        ok(%{"id" => "bill_4Gxy", "url" => "https://app.abacatepay.com/pay/bill_4Gxy", "status" => "PENDING", "amount" => 1470})
      end)

      assert AbacatePay.create_checkout(%{
               product_id: "prod_ACE6",
               seats: 3,
               reference: "our-id",
               return_url: "https://chat.test/app/servers/s1",
               completion_url: "https://chat.test/app/servers/s1?billing=our-id",
               retries: 4,
               retry_every_days: 2
             }) == {:ok, %{checkout_id: "bill_4Gxy", url: "https://app.abacatepay.com/pay/bill_4Gxy"}}

      assert_received {:api, "POST", "/v2/subscriptions/create", _, body, ["Bearer abc_dev_test"]}

      # Nothing about the payer goes to the provider from here: its checkout asks them.
      assert body == %{
               "items" => [%{"id" => "prod_ACE6", "quantity" => 3}],
               "externalId" => "our-id",
               "returnUrl" => "https://chat.test/app/servers/s1",
               "completionUrl" => "https://chat.test/app/servers/s1?billing=our-id",
               "retryPolicy" => %{"maxRetry" => 4, "retryEvery" => 2}
             }
    end
  end

  describe "a subscription" do
    test "does not exist while its checkout is unpaid" do
      api(fn "GET", "/v2/subscriptions/get", _, _ -> refused("Subscription not found") end)

      assert AbacatePay.find_subscription("our-id") == {:ok, nil}
      assert_received {:api, "GET", "/v2/subscriptions/get", %{"externalId" => "our-id"}, nil, _}
    end

    test "is found by our reference once paid, with the end of the paid period" do
      api(fn "GET", _, _, _ -> ok(subscription()) end)

      assert AbacatePay.find_subscription("our-id") ==
               {:ok, %{id: "subs_CQBU", status: :active, paid_until: ~U[2026-12-21 23:59:59Z]}}
    end

    test "is read by its own id" do
      api(fn "GET", _, _, _ -> ok(subscription(%{"status" => "CANCELLED", "nextChargeAt" => nil})) end)

      assert AbacatePay.get_subscription("subs_CQBU") ==
               {:ok, %{id: "subs_CQBU", status: :cancelled, paid_until: ~U[2026-12-21 23:59:59Z]}}

      assert_received {:api, "GET", "/v2/subscriptions/get", %{"id" => "subs_CQBU"}, nil, _}
    end

    test "in a state this module doesn't know is pending, and without dates has no paid period" do
      api(fn "GET", _, _, _ -> ok(%{"id" => "subs_CQBU", "status" => "SOMETHING_NEW"}) end)
      assert AbacatePay.get_subscription("subs_CQBU") == {:ok, %{id: "subs_CQBU", status: :pending, paid_until: nil}}
    end

    test "is cancelled by its id" do
      api(fn "POST", "/v2/subscriptions/cancel", _, _ -> ok(subscription(%{"status" => "CANCELLED"})) end)

      assert AbacatePay.cancel_subscription("subs_CQBU") == :ok
      assert_received {:api, "POST", "/v2/subscriptions/cancel", _, %{"id" => "subs_CQBU"}, _}
    end
  end

  describe "failures" do
    test "a refusal carries their message; any other error does not look like 'not paid yet'" do
      api(fn _, _, _, _ -> refused("Provide id, externalId or customerId") end)

      assert AbacatePay.find_subscription("our-id") == {:error, {:provider, "Provide id, externalId or customerId"}}
      assert AbacatePay.get_subscription("subs_x") == {:error, {:provider, "Provide id, externalId or customerId"}}
      assert AbacatePay.cancel_subscription("subs_x") == {:error, {:provider, "Provide id, externalId or customerId"}}
    end

    test "an answer that is not theirs is 'unreachable'" do
      Req.Test.stub(AbacatePay, fn conn -> Plug.Conn.send_resp(conn, 502, "bad gateway") end)
      assert AbacatePay.get_subscription("subs_x") == {:error, :unreachable}

      Req.Test.stub(AbacatePay, fn conn -> Req.Test.transport_error(conn, :timeout) end)
      assert AbacatePay.get_subscription("subs_x") == {:error, :unreachable}
    end

    test "a 200 that is not a success is not taken as one" do
      api(fn _, _, _, _ -> {200, %{"success" => false, "data" => nil, "error" => "nope"}} end)
      assert AbacatePay.get_subscription("subs_x") == {:error, {:provider, "nope"}}
    end
  end
end
