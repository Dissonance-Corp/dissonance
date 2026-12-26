defmodule Dissonance.Repo.Migrations.CreateServerEmojis do
  use Ecto.Migration

  # Custom emoji per server (Discord-style): used in messages as `<:name:id>`
  # (`<a:name:id>` when animated) and as reactions, from any server or DM.
  def change do
    create table(:server_emojis, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :server_id, references(:servers, type: :binary_id, on_delete: :delete_all), null: false
      add :uploaded_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :name, :string, null: false
      # File under /uploads (same storage as attachments).
      add :url, :string, null: false
      add :animated, :boolean, null: false, default: false

      timestamps()
    end

    create unique_index(:server_emojis, [:server_id, :name])

    # New "manage emoji" permission (bit 12 = 4096, see Dissonance.Servers.Permissions):
    # the seeded Owner and Admin roles had every permission that existed, give it to them too.
    execute(
      "UPDATE roles SET permissions = permissions | 4096 WHERE NOT is_default AND name IN ('Owner', 'Admin')",
      "UPDATE roles SET permissions = permissions & ~4096"
    )
  end
end
