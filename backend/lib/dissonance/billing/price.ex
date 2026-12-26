defmodule Dissonance.Billing.Price do
  @moduledoc """
  One line of the catalog: what a seat costs per cycle in one currency
  (`Dissonance.Billing`). Edited in the database, not in the code.
  """
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "billing_prices" do
    # "monthly" | "yearly"
    field :cycle, :string
    # "BRL" | "USD"
    field :currency, :string
    # One seat, per cycle, in the currency's smallest unit.
    field :amount_cents, :integer
    # What the payer reads on the provider's checkout.
    field :label, :string
    # How long a failed renewal is retried before the subscription ends.
    field :grace_days, :integer
    field :active, :boolean, default: true
    # The provider that holds this price's product, and the product there.
    field :provider, :string
    field :provider_product_id, :string

    timestamps()
  end
end
