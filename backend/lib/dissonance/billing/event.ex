defmodule Dissonance.Billing.Event do
  @moduledoc """
  One event the payment provider sent (`Dissonance.Billing.Webhooks`). It keeps what
  points at a subscription and how processing went, never the payload: that carries the
  payer's name, e-mail and document.
  """
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "billing_events" do
    field :provider, :string
    # The provider's id for the event: the same when it sends the event again.
    field :provider_event_id, :string
    field :type, :string
    field :reference, :string
    field :provider_subscription_id, :string
    # "synced" | "ignored" | "unconfirmed" | "failed"; nil while it waits.
    field :outcome, :string
    field :processed_at, :utc_datetime
    field :attempts, :integer, default: 0
    field :next_attempt_at, :utc_datetime

    belongs_to :subscription, Dissonance.Billing.Subscription

    timestamps()
  end
end
