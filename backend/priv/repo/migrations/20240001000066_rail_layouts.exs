defmodule Dissonance.Repo.Migrations.RailLayouts do
  use Ecto.Migration

  # Each person's server rail, top to bottom — servers and folders of servers.
  # One row per person, replaced whole on every change (see Dissonance.Rail).
  def change do
    create table(:rail_layouts, primary_key: false) do
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all),
        primary_key: true

      add :items, {:array, :map}, null: false, default: []

      timestamps(inserted_at: false)
    end
  end
end
