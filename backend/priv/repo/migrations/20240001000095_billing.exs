defmodule Dissonance.Repo.Migrations.Billing do
  use Ecto.Migration

  # Charging for hosting (docs/hosting-plans.md, step 3):
  # * billing_prices: the catalog. What one seat costs per cycle and currency, how long a
  #   failed renewal is retried, and the provider's product once it exists there.
  # * billing_subscriptions: who pays how many seats of which server, until when. Its id
  #   is the reference the payment provider gets; a server's seats are the sum of its
  #   active subscriptions.
  # Nothing reads these while BILLING is off or no provider is configured.
  def up do
    create table(:billing_prices, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :cycle, :string, null: false
      add :currency, :string, null: false
      # One seat, per cycle, in the currency's smallest unit.
      add :amount_cents, :integer, null: false
      # What the payer reads on the provider's checkout.
      add :label, :string, null: false
      add :grace_days, :integer, null: false
      add :active, :boolean, null: false, default: true
      add :provider, :string
      add :provider_product_id, :string

      timestamps()
    end

    create unique_index(:billing_prices, [:cycle, :currency],
             where: "active",
             name: :billing_prices_active_index
           )

    create table(:billing_subscriptions, primary_key: false) do
      add :id, :binary_id, primary_key: true
      # Kept when the server or the payer goes: a record of what was charged.
      add :server_id, references(:servers, type: :binary_id, on_delete: :nilify_all)
      add :payer_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :price_id, references(:billing_prices, type: :binary_id, on_delete: :nilify_all)
      add :seats, :integer, null: false
      add :cycle, :string, null: false
      add :currency, :string, null: false
      # Seats times the price of one, as charged each cycle.
      add :amount_cents, :integer, null: false
      add :status, :string, null: false, default: "pending"
      add :provider, :string, null: false
      add :provider_checkout_id, :string
      add :provider_subscription_id, :string
      add :checkout_url, :text
      add :paid_until, :utc_datetime
      add :cancelled_at, :utc_datetime

      timestamps()
    end

    create index(:billing_subscriptions, [:server_id, :status])
    create index(:billing_subscriptions, [:payer_id])
    create unique_index(:billing_subscriptions, [:provider, :provider_subscription_id])

    execute("""
    INSERT INTO billing_prices (id, cycle, currency, amount_cents, label, grace_days, active, inserted_at, updated_at) VALUES
      (gen_random_uuid(), 'monthly', 'BRL', 490, 'Dissonance: vaga de servidor (mensal)', 7, true, now(), now()),
      (gen_random_uuid(), 'yearly', 'BRL', 3990, 'Dissonance: vaga de servidor (anual)', 30, true, now(), now()),
      (gen_random_uuid(), 'monthly', 'USD', 290, 'Dissonance: server seat (monthly)', 7, true, now(), now()),
      (gen_random_uuid(), 'yearly', 'USD', 2390, 'Dissonance: server seat (yearly)', 30, true, now(), now())
    """)
  end

  def down do
    drop table(:billing_subscriptions)
    drop table(:billing_prices)
  end
end
