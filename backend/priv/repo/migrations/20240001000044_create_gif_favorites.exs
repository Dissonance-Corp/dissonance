defmodule Dissonance.Repo.Migrations.CreateGifFavorites do
  use Ecto.Migration

  # A user's starred GIFs, kept on the server so web and desktop share them:
  # from a GIF search, a message, or uploaded straight into the list.
  def change do
    create table(:gif_favorites, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      # What gets sent: an external GIF URL or one of our /uploads files.
      add :url, :string, size: 1024, null: false
      # Small animated rendition for the picker grid (the url when none).
      add :preview_url, :string, size: 1024
      add :width, :integer
      add :height, :integer
      add :title, :string

      timestamps(updated_at: false)
    end

    create unique_index(:gif_favorites, [:user_id, :url])
  end
end
