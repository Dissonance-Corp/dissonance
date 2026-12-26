defmodule Dissonance.Repo.Migrations.Threads do
  use Ecto.Migration

  # Threads: a side conversation started from a message in a text channel. A
  # thread is a channel of type "thread" in the same server, so messages, reactions, pins,
  # search, read state and the channel's websocket topic work in it as they are.
  #
  #   channels.parent_channel_id  -- the text channel it belongs to (deleted with it)
  #   channels.parent_message_id  -- the message it started from: one thread per message
  #   channels.starter_id         -- who started it (may rename, archive, delete)
  #   channels.archived_at        -- archived by hand (a week without messages archives too,
  #                                  worked out when listing; a new message clears both)
  #   thread_members              -- who follows it: the starter, whoever posted, or chose
  #                                  "Follow". They are the ones notified.
  def change do
    alter table(:channels) do
      add :parent_channel_id, references(:channels, type: :binary_id, on_delete: :delete_all)
      add :parent_message_id, references(:messages, type: :binary_id, on_delete: :delete_all)
      add :starter_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :archived_at, :utc_datetime
    end

    create unique_index(:channels, [:parent_message_id], where: "parent_message_id IS NOT NULL")
    create index(:channels, [:parent_channel_id], where: "parent_channel_id IS NOT NULL")

    create table(:thread_members, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :thread_id, references(:channels, type: :binary_id, on_delete: :delete_all), null: false
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :followed, :boolean, null: false, default: true

      timestamps(type: :utc_datetime)
    end

    create unique_index(:thread_members, [:thread_id, :user_id])
    create index(:thread_members, [:user_id])
  end
end
