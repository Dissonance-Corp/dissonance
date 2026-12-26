defmodule Dissonance.Repo.Migrations.E2eeDevices do
  use Ecto.Migration

  # End-to-end encrypted messages (docs/e2ee.md, step 4): what the server keeps of each
  # device. Public material only: the key a device signs with, and the key packages others
  # take to add it to a conversation while it is offline.
  def change do
    # One device per signed-in session. When the session ends (sign out, revoked, expired
    # and purged) the device goes with it, and so do its key packages: the other apps
    # then see a device the server no longer lists and remove it from their groups.
    create table(:e2ee_devices, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false

      add :session_id, references(:sessions, type: :binary_id, on_delete: :delete_all),
        null: false

      # Ed25519 public key, 32 bytes.
      add :signature_key, :binary, null: false

      timestamps(updated_at: false)
    end

    create unique_index(:e2ee_devices, [:session_id])
    create index(:e2ee_devices, [:user_id])

    # Opaque to the server (MLS KeyPackage bytes). A one-time package is deleted when it
    # is handed out; the last-resort one stays, for when the others ran out.
    create table(:e2ee_key_packages, primary_key: false) do
      add :id, :binary_id, primary_key: true

      add :device_id, references(:e2ee_devices, type: :binary_id, on_delete: :delete_all),
        null: false

      add :data, :binary, null: false
      add :last_resort, :boolean, null: false, default: false

      timestamps(updated_at: false, type: :utc_datetime_usec)
    end

    create index(:e2ee_key_packages, [:device_id, :inserted_at])

    create unique_index(:e2ee_key_packages, [:device_id],
             where: "last_resort",
             name: :e2ee_key_packages_one_last_resort
           )
  end
end
