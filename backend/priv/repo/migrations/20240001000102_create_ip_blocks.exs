defmodule Dissonance.Repo.Migrations.CreateIpBlocks do
  use Ecto.Migration

  # Addresses an admin blocked from the "Ataques" tab (Dissonance.Security).
  def change do
    create table(:ip_blocks, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :ip, :string, null: false
      # Null: until an admin unblocks it.
      add :until, :utc_datetime
      add :reason, :string, null: false, default: ""
      add :blocked_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)

      timestamps(type: :utc_datetime)
    end

    create unique_index(:ip_blocks, [:ip])
  end
end
