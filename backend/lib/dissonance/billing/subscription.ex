defmodule Dissonance.Billing.Subscription do
  @moduledoc """
  Someone paying for seats of a server (`Dissonance.Billing`). Its id is the reference the
  payment provider is given.

  `status`:
    * `"pending"`: the checkout was made and not paid (yet).
    * `"active"`: paid; its seats count.
    * `"cancelled"`: it won't renew; its seats count until `paid_until`.
    * `"ended"`: over. Its seats count for nothing.
  """
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @statuses ~w(pending active cancelled ended)

  schema "billing_subscriptions" do
    field :seats, :integer
    field :cycle, :string
    field :currency, :string
    # Seats times the price of one, as charged each cycle.
    field :amount_cents, :integer
    field :status, :string, default: "pending"
    field :provider, :string
    field :provider_checkout_id, :string
    field :provider_subscription_id, :string
    field :checkout_url, :string
    field :paid_until, :utc_datetime
    field :cancelled_at, :utc_datetime
    # When the provider was last asked about it (`Dissonance.Billing.reconcile_due/1`).
    field :synced_at, :utc_datetime

    belongs_to :server, Dissonance.Servers.Server
    belongs_to :payer, Dissonance.Accounts.User
    belongs_to :price, Dissonance.Billing.Price

    timestamps()
  end

  def statuses, do: @statuses

  @doc "A new subscription, before its checkout exists at the provider."
  def new_changeset(attrs) do
    %__MODULE__{}
    |> cast(attrs, [:server_id, :payer_id, :price_id, :seats, :cycle, :currency, :amount_cents, :provider])
    |> validate_required([:server_id, :payer_id, :price_id, :seats, :cycle, :currency, :amount_cents, :provider])
    |> validate_number(:seats, greater_than: 0)
  end

  @doc "What changes after it is made: the provider's ids, the state, the paid period."
  def state_changeset(subscription, attrs) do
    subscription
    |> cast(attrs, [:status, :provider_checkout_id, :provider_subscription_id, :checkout_url, :paid_until, :cancelled_at, :synced_at])
    |> validate_inclusion(:status, @statuses)
    |> unique_constraint([:provider, :provider_subscription_id])
  end
end
