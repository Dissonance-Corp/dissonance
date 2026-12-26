defmodule Dissonance.Billing.Provider do
  @moduledoc """
  What `Dissonance.Billing` needs from a payment provider. Nothing outside the provider's
  own module knows which one is in use (docs/hosting-plans.md, section 7).

  A provider never decides anything about servers or seats: it makes checkouts, and says
  what state a subscription is in when asked.
  """

  alias Dissonance.Billing.Price

  @typedoc "A subscription as the provider reports it."
  @type remote :: %{
          id: String.t(),
          status: :pending | :active | :cancelled,
          # The end of the period already paid, when the provider knows it.
          paid_until: DateTime.t() | nil
        }

  @typedoc "Why a call failed: the provider's own message, or that it could not be reached."
  @type failure :: {:provider, String.t()} | :unreachable

  @doc "A name for the `provider` columns."
  @callback name() :: String.t()

  @doc """
  Whether it can sell on this instance: its credentials are set, and they are of the
  kind the instance asks for (test ones only where `Dissonance.Billing.test_mode?/0`).
  """
  @callback configured?() :: boolean()

  @doc "What is wrong with its configuration, in words for the operator's log; nil when nothing is."
  @callback problem() :: String.t() | nil
  @optional_callbacks problem: 0

  @doc "The currencies it can charge in."
  @callback currencies() :: [String.t()]

  @doc "The provider's product for a catalog price, created there the first time."
  @callback ensure_product(Price.t()) :: {:ok, String.t()} | {:error, failure()}

  @doc """
  A checkout for `seats` of `product_id`, to be paid on the provider's page at `url`.
  `reference` is our subscription's id; `retries` and `retry_every_days` say how a failed
  renewal is tried again.
  """
  @callback create_checkout(%{
              product_id: String.t(),
              seats: pos_integer(),
              reference: String.t(),
              return_url: String.t(),
              completion_url: String.t(),
              retries: pos_integer(),
              retry_every_days: pos_integer()
            }) :: {:ok, %{checkout_id: String.t(), url: String.t()}} | {:error, failure()}

  @doc "The subscription a paid checkout became, by our reference; `{:ok, nil}` while unpaid."
  @callback find_subscription(reference :: String.t()) ::
              {:ok, remote() | nil} | {:error, failure()}

  @doc "A subscription by the provider's own id: the state that counts."
  @callback get_subscription(id :: String.t()) :: {:ok, remote()} | {:error, failure()}

  @doc """
  The state of the checkout a subscription was bought with, by our reference: paid,
  refunded, under dispute (a chargeback, open or lost), or still pending.
  """
  @callback get_checkout(reference :: String.t()) ::
              {:ok, %{status: :pending | :paid | :refunded | :disputed}} | {:error, failure()}

  @doc "Stops a subscription at the provider: it is not charged again."
  @callback cancel_subscription(id :: String.t()) :: :ok | {:error, failure()}

  @doc """
  Whether a webhook request is this provider's: the body exactly as sent, the request's
  headers (lowercase names) and its query. `{:error, :not_configured}` when this instance
  has no secret to check against.
  """
  @callback verify_webhook(raw_body :: binary(), headers :: map(), query :: map()) ::
              :ok | {:error, :not_configured | :unauthorized}

  @doc """
  What a webhook's parsed body points at: the event's own id (the same when the provider
  sends it again), its type, and the subscription it is about, by our reference and by the
  provider's id (either may be missing).
  """
  @callback webhook_event(params :: map()) ::
              {:ok,
               %{
                 id: String.t(),
                 type: String.t(),
                 reference: String.t() | nil,
                 subscription_id: String.t() | nil
               }}
              | {:error, :malformed}
end
