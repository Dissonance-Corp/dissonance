defmodule Dissonance.Repo.Migrations.BillingEvents do
  use Ecto.Migration

  # The payment provider's events (docs/hosting-plans.md, step 3): one row per event it
  # sent, so a repeated one is not processed twice and one that could not be processed is
  # tried again. Only what points at a subscription is kept: the event's payload carries
  # the payer's name, e-mail and document, and none of that is stored here.
  def change do
    create table(:billing_events, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :provider, :string, null: false
      add :provider_event_id, :string, null: false
      add :type, :string, null: false
      # Our subscription's id, as the provider echoes it, and the provider's own id for it.
      add :reference, :string
      add :provider_subscription_id, :string

      add :subscription_id,
          references(:billing_subscriptions, type: :binary_id, on_delete: :nilify_all)

      # "synced" | "ignored" | "unconfirmed" | "failed"; null while it waits.
      add :outcome, :string
      add :processed_at, :utc_datetime
      add :attempts, :integer, null: false, default: 0
      add :next_attempt_at, :utc_datetime, null: false

      timestamps()
    end

    create unique_index(:billing_events, [:provider, :provider_event_id])

    create index(:billing_events, [:next_attempt_at],
             where: "processed_at IS NULL",
             name: :billing_events_waiting_index
           )
  end
end
