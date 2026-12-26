defmodule Dissonance.Repo.Migrations.E2eeBackups do
  use Ecto.Migration

  # A person's backup of their end-to-end encrypted conversations (docs/e2ee.md §15).
  # Opaque to the server: the root key, wrapped under a recovery key it never sees, and
  # records sealed with the root key.
  def change do
    create table(:e2ee_backups, primary_key: false) do
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all),
        primary_key: true

      # The layout of `wrapped_root` (dissonance_e2ee::backup).
      add :version, :integer, null: false
      add :wrapped_root, :binary, null: false

      timestamps(type: :utc_datetime_usec)
    end

    # Written in order: a device reads what was written after the last `seq` it saw.
    execute "CREATE SEQUENCE e2ee_backup_record_seq", "DROP SEQUENCE e2ee_backup_record_seq"

    create table(:e2ee_backup_records, primary_key: false) do
      add :user_id,
          references(:e2ee_backups, column: :user_id, type: :binary_id, on_delete: :delete_all),
          primary_key: true

      # Chosen by the app (a message id, `verified:<user>`, …).
      add :record_id, :string, size: 200, primary_key: true
      add :data, :binary, null: false
      # From e2ee_backup_record_seq on every write: a record written again moves to the end.
      add :seq, :bigint, null: false

      timestamps(type: :utc_datetime_usec)
    end

    create index(:e2ee_backup_records, [:user_id, :seq])
  end
end
