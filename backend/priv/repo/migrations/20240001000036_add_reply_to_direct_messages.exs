defmodule Dissonance.Repo.Migrations.AddReplyToDirectMessages do
  use Ecto.Migration

  def change do
    alter table(:direct_messages) do
      # Self-referential FK for replies (same shape as messages.reply_to_id).
      add :reply_to_id, references(:direct_messages, type: :binary_id, on_delete: :nilify_all)
    end
  end
end
