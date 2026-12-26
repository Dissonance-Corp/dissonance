defmodule Dissonance.Repo.Migrations.PasswordTokens do
  use Ecto.Migration

  # E-mail links that let someone set a password on an EXISTING account:
  #   setup -- an account that came from Google and has no password yet
  #   reset -- the usual "forgot my password" for a password account
  #
  # Only the SHA-256 of the token is stored (never the token itself), each row is
  # single use (`used_at`) and short lived (`expires_at`). `email` is the address the
  # link was sent to: if the account's e-mail is not that any more, the link is dead.
  #
  # Nothing here touches existing data: `google_sub`, `email` and every other column
  # stay as they are, so the Google sign-in routes keep working.
  def change do
    alter table(:users) do
      # When we learned this address really belongs to the person. Google only hands
      # out the address of a verified account, so those are backfilled below.
      add :email_verified_at, :utc_datetime
    end

    create table(:password_tokens, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :token_hash, :string, null: false
      add :purpose, :string, null: false
      add :email, :string, null: false
      add :expires_at, :utc_datetime, null: false
      add :used_at, :utc_datetime

      timestamps(updated_at: false, type: :utc_datetime)
    end

    create unique_index(:password_tokens, [:token_hash])
    create index(:password_tokens, [:user_id])

    create constraint(:password_tokens, :purpose_known, check: "purpose IN ('setup', 'reset')")

    execute(
      "UPDATE users SET email_verified_at = inserted_at WHERE google_sub IS NOT NULL AND email IS NOT NULL",
      "SELECT 1"
    )
  end
end
