defmodule Dissonance.Repo.Migrations.E2eeConversations do
  use Ecto.Migration

  # End-to-end encrypted messages (docs/e2ee.md, step 4): an encrypted conversation is one
  # MLS group, and the server puts everything it receives for it in one order.
  def change do
    alter table(:direct_conversations) do
      # The protocol ("mls1") once a member turned encryption on; nil until then. One way.
      add :e2ee, :string
      # Which group this is: 0 for the first, +1 each time the encryption is reset. The
      # group's id is "<conversation id>:<generation>".
      add :e2ee_generation, :integer, null: false, default: 0
      # The group's epoch (its key generation): +1 with each accepted commit.
      add :e2ee_epoch, :bigint, null: false, default: 0
      # The last number handed out in the conversation's sequence.
      add :e2ee_seq, :bigint, null: false, default: 0
      # Public group information of the current epoch: how a member's new device joins.
      add :e2ee_group_info, :binary
      add :e2ee_since, :utc_datetime
    end

    # Its text is in an event of the conversation, as ciphertext; `content` stays empty.
    alter table(:direct_messages) do
      add :encrypted, :boolean, null: false, default: false
    end

    # The sequence: every message, edit, commit and proposal of an encrypted conversation,
    # as the opaque bytes the sender produced. Devices read it in `seq` order.
    create table(:e2ee_events, primary_key: false) do
      add :id, :binary_id, primary_key: true

      add :conversation_id,
          references(:direct_conversations, type: :binary_id, on_delete: :delete_all),
          null: false

      add :generation, :integer, null: false
      add :seq, :bigint, null: false
      # "message" | "edit" | "commit" | "proposal"
      add :kind, :string, null: false
      # The epoch the sender made it in.
      add :epoch, :bigint, null: false
      # nil once the message it carried was deleted.
      add :data, :binary
      add :sender_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      # Not a foreign key: a device's row goes away with its session, the event stays.
      add :sender_device_id, :binary_id
      # The message a "message" event created, or an "edit" event changes.
      add :message_id, references(:direct_messages, type: :binary_id, on_delete: :delete_all)

      timestamps(updated_at: false, type: :utc_datetime_usec)
    end

    create unique_index(:e2ee_events, [:conversation_id, :seq])
    create index(:e2ee_events, [:message_id], where: "message_id IS NOT NULL")

    # A welcome waiting for a device that a commit added while it was offline.
    create table(:e2ee_welcomes, primary_key: false) do
      add :id, :binary_id, primary_key: true

      add :conversation_id,
          references(:direct_conversations, type: :binary_id, on_delete: :delete_all),
          null: false

      add :device_id, references(:e2ee_devices, type: :binary_id, on_delete: :delete_all),
        null: false

      add :generation, :integer, null: false
      # The device reads the conversation's sequence after this number.
      add :seq, :bigint, null: false
      add :data, :binary, null: false

      timestamps(updated_at: false, type: :utc_datetime_usec)
    end

    create index(:e2ee_welcomes, [:device_id])
    create index(:e2ee_welcomes, [:conversation_id])
  end
end
