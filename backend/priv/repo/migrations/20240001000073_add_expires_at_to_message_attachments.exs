defmodule Dissonance.Repo.Migrations.AddExpiresAtToMessageAttachments do
  use Ecto.Migration

  # Clips of a live are kept for a day (Dissonance.ClipExpiry deletes them after).
  def change do
    alter table(:message_attachments) do
      add :expires_at, :utc_datetime
    end

    create index(:message_attachments, [:expires_at], where: "expires_at IS NOT NULL")
  end
end
