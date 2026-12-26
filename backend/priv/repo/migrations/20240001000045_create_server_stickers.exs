defmodule Dissonance.Repo.Migrations.CreateServerStickers do
  use Ecto.Migration

  # Stickers per server (Discord-style): sent alone as `<sticker:id>` and
  # shown big, usable by every member in any server or DM, like the custom
  # emoji. Managed with the same "manage emoji & stickers" permission.
  def change do
    create table(:server_stickers, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :server_id, references(:servers, type: :binary_id, on_delete: :delete_all), null: false
      add :uploaded_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :name, :string, null: false
      add :description, :string
      # A related emoji (helps search and the "sticker for this emoji" hint).
      add :emoji, :string
      # File under /uploads (same storage as attachments).
      add :url, :string, null: false
      add :animated, :boolean, null: false, default: false

      timestamps()
    end

    create unique_index(:server_stickers, [:server_id, :name])
  end
end
