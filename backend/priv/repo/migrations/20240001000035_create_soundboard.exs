defmodule Dissonance.Repo.Migrations.CreateSoundboard do
  use Ecto.Migration

  # Soundboard: short sounds per server, played to everyone in a voice call, and
  # each play (for "most played" and "recent").
  def change do
    create table(:server_sounds, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :server_id, references(:servers, type: :binary_id, on_delete: :delete_all), null: false
      add :uploaded_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :name, :string, null: false
      add :emoji, :string
      # File under /uploads (same storage as attachments).
      add :url, :string, null: false
      # 0.0 to 1.0, set by whoever added it.
      add :volume, :float, null: false, default: 1.0

      timestamps()
    end

    create index(:server_sounds, [:server_id])

    create table(:sound_plays, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :sound_id, references(:server_sounds, type: :binary_id, on_delete: :delete_all), null: false
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false

      timestamps(updated_at: false)
    end

    create index(:sound_plays, [:sound_id])
    create index(:sound_plays, [:user_id, :inserted_at])

    # New "manage sounds" permission (bit 11 = 2048, see Dissonance.Servers.Permissions):
    # the seeded Owner and Admin roles had every permission that existed, give it to them too.
    execute(
      "UPDATE roles SET permissions = permissions | 2048 WHERE NOT is_default AND name IN ('Owner', 'Admin')",
      "UPDATE roles SET permissions = permissions & ~2048"
    )
  end
end
