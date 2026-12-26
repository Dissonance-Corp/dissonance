defmodule Dissonance.Repo.Migrations.RepairDmAttachmentsShape do
  @moduledoc """
  The first version of `DropDeletedMessageAttachments` set `direct_messages.attachments` to
  `'{}'` on deleted DMs. That column is a single jsonb holding a list, so `'{}'` became an
  empty object, which Ecto can't load as a list: any conversation with a deleted message
  failed to load. Every non-list value goes back to an empty list (there was nothing in them).
  """
  use Ecto.Migration

  def up do
    execute("""
    UPDATE direct_messages SET attachments = '[]'::jsonb
    WHERE attachments IS NULL OR jsonb_typeof(attachments) <> 'array'
    """)
  end

  def down, do: :ok
end
