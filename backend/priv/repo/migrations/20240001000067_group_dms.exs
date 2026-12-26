defmodule Dissonance.Repo.Migrations.GroupDms do
  use Ecto.Migration

  # A DM conversation can be a group (up to 10 people, with a name, an icon
  # and an owner). The tables already keep a conversation's people in a join table; this
  # adds what a group needs. Existing conversations are `direct` (one-to-one).
  def change do
    alter table(:direct_conversations) do
      add :kind, :string, null: false, default: "direct"
      add :name, :string
      add :icon_url, :string
      add :owner_id, references(:users, type: :binary_id, on_delete: :nilify_all)
    end

    # Since when each person is in the conversation: the member there longest becomes the
    # owner when the owner leaves.
    alter table(:direct_conversation_members) do
      add :inserted_at, :utc_datetime_usec, null: false, default: fragment("now()")
    end

    # A message, or a line about the group ("Ana added Bruno"): `kind` says which, `meta`
    # carries what the line needs (who, the new name).
    alter table(:direct_messages) do
      add :kind, :string, null: false, default: "default"
      add :meta, :map, null: false, default: %{}
    end
  end
end
