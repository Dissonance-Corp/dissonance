defmodule Dissonance.Billing.Providers.AbacatePay do
  @moduledoc """
  AbacatePay (https://docs.abacatepay.com), the first `Dissonance.Billing.Provider`.

  Its v2 API as this module uses it, checked against the test mode on 2026-11-21:

    * `Authorization: Bearer <key>`; a test key starts with `abc_dev_`. Every answer is
      `{"success", "data", "error"}`; something not found is a 400 with its message.
    * A product (`/products/create`) is a price with a cycle. It can't be changed
      afterwards, so the product's reference carries the cycle and the amount: another
      price is another product.
    * `/subscriptions/create` makes a checkout (`bill_…`) for one product and a quantity.
      The subscription (`subs_…`) exists once it is paid.
    * `/subscriptions/get` finds that subscription by our reference (`?externalId=`) or by
      its id (`?id=`). **Its answers lag:** after a cancel it kept saying `ACTIVE` for about
      two minutes, for whichever of the two had been asked before. The reference is used
      once, to learn the id, and `Dissonance.Billing.Webhooks` asks again when an answer
      does not yet agree with an event.
    * It charges in BRL only.
    * A webhook carries the secret typed when it was created, in `X-Webhook-Secret` (and in
      the `webhookSecret` query parameter), and `X-Webhook-Signature`: the base64 of an
      HMAC-SHA256 of the raw body. That signature's key is a constant printed in their
      documentation, the same for every account, so it shows the body arrived whole;
      only the secret shows who sent it.

  Set `ABACATEPAY_API_KEY` to use it, and `ABACATEPAY_WEBHOOK_SECRET` to receive its
  webhooks at `/api/webhooks/abacatepay`.
  """

  @behaviour Dissonance.Billing.Provider

  alias Dissonance.Billing.Price

  require Logger

  @base "https://api.abacatepay.com/v2"
  # From https://docs.abacatepay.com/pages/notificacoes/seguranca (read on 2026-11-21). Not a
  # secret: it is the same for every account.
  @signature_key "t9dXRhHHo3yDEj5pVDYz0frf7q6bMKyMRmxxCPIPp3RCplBfXRxqlC6ZpiWmOqj4L63qEaeUOtrCI8P0VMUgo6iIga2ri9ogaHFs0WIIywSMg0q7RmBfybe1E5XJcfC4IW3alNqym0tXoAKkzvfEjZxV6bE0oG2zJrNNYmUCKZyV0KZ3JS8Votf9EAWWYdiDkMkpbMdPggfh1EqHlVkMiTady6jOR3hyzGEHrIz2Ret0xHKMbiqkr9HS1JhNHDX9"
  @cycles %{"monthly" => "MONTHLY", "yearly" => "ANNUALLY"}

  @impl true
  def name, do: "abacatepay"

  # A test key sells only where the instance says its payments are a rehearsal
  # (BILLING=test), and a live key only where they are real.
  @impl true
  def configured? do
    case api_key() do
      nil -> false
      key -> test_key?(key) == Dissonance.Billing.test_mode?()
    end
  end

  @doc "Whether a key is of their test mode, where anyone can simulate a payment."
  def test_key?(key) when is_binary(key), do: String.starts_with?(key, "abc_dev_")
  def test_key?(_), do: false

  @impl true
  def problem do
    key = api_key()
    test_mode? = Dissonance.Billing.test_mode?()

    cond do
      key == nil ->
        "ABACATEPAY_API_KEY is not set: nothing can be bought."

      test_key?(key) and not test_mode? ->
        "ABACATEPAY_API_KEY is a test key (abc_dev_...) with BILLING=on: nothing is sold, since anyone can simulate a payment in test mode. Use the live key, or BILLING=test to rehearse."

      not test_key?(key) and test_mode? ->
        "BILLING=test with a live ABACATEPAY_API_KEY: nothing is sold, so a rehearsal never charges real money. Use the test key (abc_dev_...), or BILLING=on."

      webhook_secret() == nil ->
        "ABACATEPAY_WEBHOOK_SECRET is not set: the provider's webhooks are refused. Payments are still confirmed when the payer comes back and by the hourly check, only later."

      true ->
        nil
    end
  end

  @impl true
  def currencies, do: ["BRL"]

  @doc "The reference of a price's product there: the cycle and the amount it charges."
  def product_reference(%Price{cycle: cycle, amount_cents: amount}), do: "dissonance-seat-#{cycle}-#{amount}"

  @impl true
  def ensure_product(%Price{} = price) do
    reference = product_reference(price)

    case request(:get, "/products/get", params: [externalId: reference]) do
      {:ok, product} ->
        same_product(product, price)

      # Not there yet (their "not found" is a 400 like any other refusal).
      {:error, {:provider, _}} ->
        with {:ok, product} <-
               request(:post, "/products/create",
                 json: %{
                   externalId: reference,
                   name: price.label,
                   price: price.amount_cents,
                   currency: price.currency,
                   cycle: Map.fetch!(@cycles, price.cycle)
                 }
               ),
             do: same_product(product, price)

      error ->
        error
    end
  end

  # A product under our reference that charges something else is never used.
  defp same_product(%{"id" => id, "price" => amount, "cycle" => cycle}, %Price{} = price) when is_binary(id) do
    if amount == price.amount_cents and cycle == @cycles[price.cycle],
      do: {:ok, id},
      else: {:error, {:provider, "the product #{product_reference(price)} charges something else"}}
  end

  defp same_product(_, _), do: {:error, {:provider, "unexpected product"}}

  @impl true
  def create_checkout(%{} = checkout) do
    body = %{
      items: [%{id: checkout.product_id, quantity: checkout.seats}],
      externalId: checkout.reference,
      returnUrl: checkout.return_url,
      completionUrl: checkout.completion_url,
      retryPolicy: %{maxRetry: checkout.retries, retryEvery: checkout.retry_every_days}
    }

    case request(:post, "/subscriptions/create", json: body) do
      {:ok, %{"id" => id, "url" => url}} when is_binary(id) and is_binary(url) -> {:ok, %{checkout_id: id, url: url}}
      {:ok, _} -> {:error, {:provider, "unexpected checkout"}}
      error -> error
    end
  end

  @impl true
  def find_subscription(reference) do
    case request(:get, "/subscriptions/get", params: [externalId: reference]) do
      {:ok, subscription} ->
        remote(subscription)

      # An unpaid checkout has no subscription yet.
      {:error, {:provider, message}} = error ->
        if String.contains?(String.downcase(message), "not found"), do: {:ok, nil}, else: error

      error ->
        error
    end
  end

  @impl true
  def get_subscription(id) do
    with {:ok, subscription} <- request(:get, "/subscriptions/get", params: [id: id]), do: remote(subscription)
  end

  @impl true
  def get_checkout(reference) do
    with {:ok, checkout} <- request(:get, "/subscriptions/checkouts/get", params: [externalId: reference]) do
      status =
        case checkout["status"] do
          "PAID" -> :paid
          "REFUNDED" -> :refunded
          # Their events show "UNDER_DISPUTE"; a lost one may be named otherwise.
          status when status in ["UNDER_DISPUTE", "DISPUTED", "LOST", "CHARGEBACK"] -> :disputed
          _ -> :pending
        end

      {:ok, %{status: status}}
    end
  end

  @impl true
  def cancel_subscription(id) do
    with {:ok, _} <- request(:post, "/subscriptions/cancel", json: %{id: id}), do: :ok
  end

  @impl true
  def verify_webhook(raw_body, headers, query) do
    secret = webhook_secret()
    given = headers["x-webhook-secret"] || query["webhookSecret"]
    signature = headers["x-webhook-signature"]

    cond do
      is_nil(secret) ->
        {:error, :not_configured}

      not is_binary(given) or not Plug.Crypto.secure_compare(given, secret) ->
        {:error, :unauthorized}

      # Their documentation says the signature always comes. A request with the right
      # secret and none is still theirs; one with a wrong signature was changed on the way.
      is_binary(signature) and not Plug.Crypto.secure_compare(signature, signature_of(raw_body)) ->
        {:error, :unauthorized}

      true ->
        :ok
    end
  end

  @doc "The value of `X-Webhook-Signature` for a body."
  def signature_of(raw_body), do: :crypto.mac(:hmac, :sha256, @signature_key, raw_body) |> Base.encode64()

  @impl true
  def webhook_event(%{"id" => id, "event" => type} = params) when is_binary(id) and is_binary(type) do
    data = if is_map(params["data"]), do: params["data"], else: %{}

    {:ok,
     %{
       id: id,
       type: type,
       # Our reference is on the checkout and on the payment, never on the subscription.
       reference: text(get_in(data, ["checkout", "externalId"])) || text(get_in(data, ["payment", "externalId"])),
       subscription_id: text(get_in(data, ["subscription", "id"]))
     }}
  end

  def webhook_event(_), do: {:error, :malformed}

  defp text(value) when is_binary(value) and value != "", do: value
  defp text(_), do: nil

  defp webhook_secret do
    case Application.get_env(:dissonance, __MODULE__, [])[:webhook_secret] do
      secret when is_binary(secret) and secret != "" -> secret
      _ -> nil
    end
  end

  defp remote(%{"id" => id, "status" => status} = subscription) when is_binary(id) do
    {:ok,
     %{
       id: id,
       status:
         case status do
           "ACTIVE" -> :active
           "CANCELLED" -> :cancelled
           _ -> :pending
         end,
       paid_until: end_of_day(subscription["currentPeriodEnd"])
     }}
  end

  defp remote(_), do: {:error, {:provider, "unexpected subscription"}}

  # `currentPeriodEnd` is a date ("2026-12-21"), the day of the next charge: paid through it.
  defp end_of_day(date) when is_binary(date) do
    case Date.from_iso8601(date) do
      {:ok, date} -> DateTime.new!(date, ~T[23:59:59], "Etc/UTC")
      _ -> nil
    end
  end

  defp end_of_day(_), do: nil

  # ---------------------------------------------------------------------------

  defp api_key do
    case Application.get_env(:dissonance, __MODULE__, [])[:api_key] do
      key when is_binary(key) and key != "" -> key
      _ -> nil
    end
  end

  # `{:ok, data}`, `{:error, {:provider, message}}` when it refused, `{:error, :unreachable}`
  # for anything else. The key is never logged.
  defp request(method, path, opts) do
    opts =
      [method: method, url: @base <> path, auth: {:bearer, api_key() || ""}, receive_timeout: 15_000, retry: false]
      |> Keyword.merge(opts)
      |> Keyword.merge(Application.get_env(:dissonance, :abacatepay_http, []))

    case Req.request(opts) do
      {:ok, %{status: status, body: %{"success" => true, "data" => data}}} when status in 200..299 ->
        {:ok, data}

      {:ok, %{status: status, body: %{"error" => message}}} when is_binary(message) ->
        if status >= 500, do: Logger.warning("[AbacatePay] #{method} #{path} status=#{status}")
        {:error, {:provider, message}}

      {:ok, %{status: status}} ->
        Logger.warning("[AbacatePay] #{method} #{path} status=#{status}")
        {:error, :unreachable}

      {:error, reason} ->
        Logger.warning("[AbacatePay] #{method} #{path} failed: #{inspect(reason)}")
        {:error, :unreachable}
    end
  end
end
