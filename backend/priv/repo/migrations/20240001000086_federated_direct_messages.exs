defmodule Dissonance.Repo.Migrations.FederatedDirectMessages do
  use Ecto.Migration

  # Direct messages across instances (docs/federation.md section 9).
  #
  #   * A conversation hosted by another instance (its hub) is mirrored here: `hub_domain`
  #     names that instance; nil is a conversation hosted here, as every one before.
  #   * The devices of someone of another instance are mirrored too, as rows of their card
  #     account without a session (the home instance lists them); their account key goes on
  #     the card.
  #   * A device publishes a second set of key packages, for conversations hosted elsewhere:
  #     their credential names its instance (`user@domain/device`).
  def up do
    alter table(:direct_conversations) do
      add :hub_domain, :string
    end

    execute "ALTER TABLE e2ee_devices ALTER COLUMN session_id DROP NOT NULL"

    alter table(:users) do
      add :home_account_key, :binary
      add :home_devices_at, :utc_datetime
    end

    alter table(:e2ee_key_packages) do
      add :federated, :boolean, null: false, default: false
    end

    # One last-resort key package per device and set.
    drop index(:e2ee_key_packages, [:device_id], name: :e2ee_key_packages_one_last_resort)

    create unique_index(:e2ee_key_packages, [:device_id, :federated],
             where: "last_resort",
             name: :e2ee_key_packages_one_last_resort
           )
  end

  def down do
    execute "DELETE FROM e2ee_key_packages WHERE federated"

    drop index(:e2ee_key_packages, [:device_id, :federated],
           name: :e2ee_key_packages_one_last_resort
         )

    create unique_index(:e2ee_key_packages, [:device_id],
             where: "last_resort",
             name: :e2ee_key_packages_one_last_resort
           )

    alter table(:e2ee_key_packages), do: remove(:federated)

    alter table(:users) do
      remove :home_account_key
      remove :home_devices_at
    end

    execute "DELETE FROM e2ee_devices WHERE session_id IS NULL"
    execute "ALTER TABLE e2ee_devices ALTER COLUMN session_id SET NOT NULL"
    alter table(:direct_conversations), do: remove(:hub_domain)
  end
end
