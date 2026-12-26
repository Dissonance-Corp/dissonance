defmodule Dissonance.Repo.Migrations.CreateDesktopReleases do
  use Ecto.Migration

  def change do
    # Desktop app builds this server hands out (installed apps don't read GitHub): one
    # row per file, published by the release workflow. `url` is under /uploads/desktop/.
    create table(:desktop_releases, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :client, :string, null: false
      add :version, :string, null: false
      add :platform, :string, null: false
      add :kind, :string, null: false
      add :filename, :string, null: false
      add :url, :string, null: false
      add :size, :bigint, null: false
      add :sha256, :string, null: false
      add :notes, :text

      timestamps(updated_at: false)
    end

    create unique_index(:desktop_releases, [:client, :version, :platform, :kind])
    create index(:desktop_releases, [:client, :platform, :kind])
  end
end
