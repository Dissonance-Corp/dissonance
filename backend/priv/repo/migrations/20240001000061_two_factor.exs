defmodule Dissonance.Repo.Migrations.TwoFactor do
  use Ecto.Migration

  # Two-factor sign-in with an authenticator app (TOTP).
  #
  #   users.totp_secret          -- the shared secret, encrypted with a key derived from
  #                                 SECRET_KEY_BASE (see Dissonance.Accounts.Totp); set while
  #                                 two-factor is on.
  #   users.totp_pending_secret  -- the secret shown during setup, until a first code proves
  #                                 the app has it.
  #   users.totp_enabled_at      -- when it was turned on (nil: off).
  #   users.totp_last_step       -- the last 30-second step accepted: a code works once.
  #   totp_backup_codes          -- ten single-use codes for a lost phone, stored hashed.
  #   login_challenges.kind      -- "email" (the e-mailed code for a new device) or "totp".
  def change do
    alter table(:users) do
      add :totp_secret, :binary
      add :totp_pending_secret, :binary
      add :totp_enabled_at, :utc_datetime
      add :totp_last_step, :bigint
    end

    create table(:totp_backup_codes, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :code_hash, :string, null: false
      add :used_at, :utc_datetime

      timestamps(updated_at: false, type: :utc_datetime)
    end

    create index(:totp_backup_codes, [:user_id])

    alter table(:login_challenges) do
      add :kind, :string, null: false, default: "email"
      # A "totp" step has no code of its own: the app makes them.
      modify :code_hash, :string, null: true, from: {:string, null: false}
    end
  end
end
