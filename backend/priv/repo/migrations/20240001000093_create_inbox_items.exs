defmodule Dissonance.Repo.Migrations.CreateInboxItems do
  use Ecto.Migration

  # The inbox (`Dissonance.Inbox`): what happened to a person while they looked elsewhere
  # (mentions, replies, reminders, calendar notices, friend requests, nudges). Unlike the
  # `notifications` table dropped in 20240001000053, every one of these is written.
  def change do
    create table(:inbox_items, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :kind, :string, null: false
      # A message the item is about (channel or direct message): it goes when the message
      # is deleted. No foreign key: the two kinds of message live in different tables.
      add :message_id, :binary_id
      # The channel of a mention or reply: reading it marks them read.
      add :channel_id, :binary_id
      add :data, :map, null: false, default: %{}
      add :read_at, :utc_datetime

      timestamps(updated_at: false, type: :utc_datetime_usec)
    end

    create index(:inbox_items, [:user_id, :inserted_at])

    create index(:inbox_items, [:user_id, :channel_id],
             where: "read_at IS NULL",
             name: :inbox_items_unread_channel
           )

    create index(:inbox_items, [:message_id], where: "message_id IS NOT NULL")
  end
end
