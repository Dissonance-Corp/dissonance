defmodule Dissonance.Repo.Migrations.TrustedDevices do
  use Ecto.Migration

  # Sign-in from a device the account has not used before asks for a code that is e-mailed
  # to the address on the account.
  #
  #   trusted_devices -- a device that already proved it holds the mailbox. The browser keeps
  #                      a random secret (a cookie); only its SHA-256 is stored here. It is
  #                      trusted for a while (`expires_at`) and every use renews it.
  #   login_challenges -- one pending "enter the code" step, created after the password was
  #                      right. Only hashes are stored (of the code and of the secret that
  #                      ties the step to the browser that asked for it). Few attempts, short
  #                      life, single use.
  def change do
    create table(:trusted_devices, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :token_hash, :string, null: false
      add :user_agent, :string
      add :expires_at, :utc_datetime, null: false

      timestamps(updated_at: false, type: :utc_datetime)
    end

    create unique_index(:trusted_devices, [:token_hash])
    create index(:trusted_devices, [:user_id])

    create table(:login_challenges, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :code_hash, :string, null: false
      add :binding_hash, :string, null: false
      add :attempts, :integer, null: false, default: 0
      add :expires_at, :utc_datetime, null: false
      add :used_at, :utc_datetime

      timestamps(updated_at: false, type: :utc_datetime)
    end

    create unique_index(:login_challenges, [:binding_hash])
    create index(:login_challenges, [:user_id])
  end
end
