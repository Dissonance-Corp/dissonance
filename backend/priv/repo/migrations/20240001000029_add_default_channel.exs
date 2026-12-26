defmodule Dissonance.Repo.Migrations.AddDefaultChannel do
  use Ecto.Migration

  def up do
    # Every server has exactly one "geral" text channel that cannot be renamed or deleted.
    alter table(:channels) do
      add :is_default, :boolean, null: false, default: false
    end

    create unique_index(:channels, [:server_id],
             where: "is_default",
             name: :channels_one_default_per_server
           )

    # Existing servers: the oldest text channel called "general"/"geral" becomes the default.
    execute """
    UPDATE channels SET is_default = true, name = 'geral'
    WHERE id IN (
      SELECT DISTINCT ON (server_id) id FROM channels
      WHERE type = 'text' AND lower(name) IN ('general', 'geral')
      ORDER BY server_id, inserted_at
    )
    """

    # Servers without one get a fresh "geral".
    execute """
    INSERT INTO channels (id, name, type, position, slowmode_seconds, is_default, server_id, inserted_at, updated_at)
    SELECT gen_random_uuid(), 'geral', 'text', 0, 0, true, s.id, now(), now()
    FROM servers s
    WHERE NOT EXISTS (SELECT 1 FROM channels c WHERE c.server_id = s.id AND c.is_default)
    """
  end

  def down do
    drop index(:channels, [:server_id], name: :channels_one_default_per_server)

    alter table(:channels) do
      remove :is_default
    end
  end
end
