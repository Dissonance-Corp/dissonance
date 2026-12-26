defmodule Dissonance.Repo.Migrations.E2eeAccountKey do
  use Ecto.Migration

  # The account key (docs/e2ee.md §15): its public half, kept with the backup it is derived
  # from (turning the backup off deletes it), and each device's signature by it.
  def change do
    alter table(:e2ee_backups) do
      # Ed25519 public key, 32 bytes. Absent for a backup made before the account key.
      add :account_key, :binary
    end

    alter table(:e2ee_devices) do
      # Ed25519 signature by the account key, 64 bytes; checked before it is stored.
      add :account_signature, :binary
    end
  end
end
