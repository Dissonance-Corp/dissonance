defmodule Dissonance.Repo.Migrations.CreateThemes do
  use Ecto.Migration

  def change do
    # Themes people make (Settings → Appearance): kept with the account so every device has
    # them, and published to the community gallery when the author chooses.
    create table(:themes, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :author_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :name, :string, null: false
      add :description, :string
      # "dark" | "light": the rules for light backgrounds follow it.
      add :base, :string, null: false
      # colors (token => #RRGGBB), radius, and how the editor made it (source, overrides).
      add :data, :map, null: false
      add :published_at, :utc_datetime
      add :uses_count, :integer, null: false, default: 0

      timestamps(type: :utc_datetime)
    end

    create index(:themes, [:author_id])
    create index(:themes, [:published_at])
    create index(:themes, [:uses_count])

    # Who used a published theme (once per person): what "most used" counts.
    create table(:theme_uses, primary_key: false) do
      add :theme_id, references(:themes, type: :binary_id, on_delete: :delete_all), null: false
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      timestamps(type: :utc_datetime, updated_at: false)
    end

    create unique_index(:theme_uses, [:theme_id, :user_id])
  end
end
