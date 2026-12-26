defmodule Dissonance.Repo.Migrations.AppSounds do
  use Ecto.Migration

  # Each person's app sounds, the same on every device (see Dissonance.AppSounds):
  # * sound_settings: one row per person, replaced whole on every change;
  # * user_sounds: their own sound files, usable for any event.
  def change do
    create table(:sound_settings, primary_key: false) do
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all),
        primary_key: true

      add :settings, :map, null: false, default: %{}

      timestamps(inserted_at: false)
    end

    create table(:user_sounds, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :name, :string, null: false
      add :url, :string, null: false
      add :size, :integer, null: false
      add :content_type, :string, null: false

      timestamps()
    end

    create index(:user_sounds, [:user_id])
  end
end
