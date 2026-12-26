defmodule Dissonance.Repo.Migrations.BillingSyncedAt do
  use Ecto.Migration

  # When the payment provider was last asked about a subscription, so the ones a webhook
  # may have been missed for are asked about again, the longest unasked first
  # (Dissonance.Billing.reconcile_due/1).
  def change do
    alter table(:billing_subscriptions) do
      add :synced_at, :utc_datetime
    end
  end
end
