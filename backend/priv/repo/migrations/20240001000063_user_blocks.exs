defmodule Dissonance.Repo.Migrations.UserBlocks do
  use Ecto.Migration

  # Blocking: `blocker` doesn't want to hear from `blocked`. One way: both can
  # block each other. The friendship between them ends when either blocks.
  def change do
    create table(:user_blocks, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :blocker_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :blocked_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false

      timestamps(updated_at: false, type: :utc_datetime)
    end

    create unique_index(:user_blocks, [:blocker_id, :blocked_id])
    create index(:user_blocks, [:blocked_id])
  end
end
