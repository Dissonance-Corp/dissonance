defmodule Dissonance.Repo.Migrations.DropNotifications do
  use Ecto.Migration

  # Never used: in-app notifications go over the `user:<id>` channel and push, and nothing
  # ever wrote here (0 rows in production on 2026-11-09). `down` recreates it as it was.
  def up do
    drop table(:notifications)
  end

  def down do
    create table(:notifications, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :type, :string, null: false
      add :data, :map, null: false, default: %{}
      add :read_at, :utc_datetime

      timestamps(updated_at: false)
    end

    create index(:notifications, [:user_id, :read_at])
    create index(:notifications, [:user_id, :inserted_at])
  end
end
