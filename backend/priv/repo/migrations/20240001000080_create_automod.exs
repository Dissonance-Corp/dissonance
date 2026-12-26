defmodule Dissonance.Repo.Migrations.CreateAutomod do
  use Ecto.Migration

  def change do
    # Assisted moderation (`Dissonance.AutoMod`): off until the owner turns it on; the
    # owner's own banned words.
    alter table(:servers) do
      add :automod_enabled, :boolean, null: false, default: false
      add :automod_words, {:array, :string}, null: false, default: []
    end

    # A message that looked wrong, for the server's moderators to review. Never acts by itself.
    create table(:mod_flags, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :server_id, references(:servers, type: :binary_id, on_delete: :delete_all), null: false
      add :channel_id, references(:channels, type: :binary_id, on_delete: :delete_all), null: false
      add :message_id, references(:messages, type: :binary_id, on_delete: :nilify_all)
      add :author_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      # A copy of the message and of the ones just before it, taken when it was flagged.
      add :content, :text, null: false
      add :context, {:array, :map}, null: false, default: []
      add :categories, {:array, :string}, null: false, default: []
      add :severity, :string, null: false
      add :reason, :text
      # "rules" or "ai".
      add :source, :string, null: false
      # "open", then "dismissed" or "actioned" (with `action`).
      add :status, :string, null: false, default: "open"
      add :action, :string
      add :reviewed_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :reviewed_at, :utc_datetime

      timestamps()
    end

    create index(:mod_flags, [:server_id, :status, :inserted_at])
    create unique_index(:mod_flags, [:message_id])
  end
end
