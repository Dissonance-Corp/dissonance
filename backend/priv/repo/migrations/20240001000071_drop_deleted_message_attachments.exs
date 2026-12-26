defmodule Dissonance.Repo.Migrations.DropDeletedMessageAttachments do
  @moduledoc """
  Messages deleted before `soft_delete_message/1` dropped attachments still list their files,
  so `Dissonance.UploadSweeper` would keep those files forever. Their attachments and link
  previews go now, like they do for a message deleted today. Deleted messages show nothing
  of either, so nobody sees a difference.

  Not reversible: the rows of deleted messages' attachments are gone.
  """
  use Ecto.Migration

  def up do
    execute("""
    DELETE FROM message_attachments
    WHERE message_id IN (SELECT id FROM messages WHERE deleted)
    """)

    execute("UPDATE messages SET embeds = '{}' WHERE deleted AND embeds <> '{}'")

    # `direct_messages.attachments` is a single jsonb holding a list (`'[]'`); `embeds` is a
    # jsonb[] like in `messages` (`'{}'`). The first version of this line wrote `'{}'` to both,
    # an empty OBJECT in jsonb, which can't load as a list (repaired by the next migration).
    execute("""
    UPDATE direct_messages SET attachments = '[]'::jsonb, embeds = '{}'
    WHERE deleted AND (attachments <> '[]'::jsonb OR embeds <> '{}')
    """)
  end

  def down, do: :ok
end
