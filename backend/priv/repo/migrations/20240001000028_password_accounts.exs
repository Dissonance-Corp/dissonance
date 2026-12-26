defmodule Dissonance.Repo.Migrations.PasswordAccounts do
  use Ecto.Migration

  def change do
    # Password-only accounts have no Google identity and may have no email.
    alter table(:users) do
      modify :email, :string, null: true, from: {:string, null: false}
      modify :google_sub, :string, null: true, from: {:string, null: false}
      add :username, :string
      add :password_hash, :string
    end

    # Usernames are stored lowercased; NULLs (Google-only users) don't clash.
    create unique_index(:users, [:username])

    # Sign-up invites (distinct from server invites): who may create an
    # account on this server.
    create table(:account_invites, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :code, :string, null: false
      add :created_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :max_uses, :integer, null: false, default: 1
      add :uses, :integer, null: false, default: 0
      add :expires_at, :utc_datetime
      add :note, :string

      timestamps()
    end

    create unique_index(:account_invites, [:code])
  end
end
