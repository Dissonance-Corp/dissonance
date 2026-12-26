defmodule Dissonance.Repo.Migrations.AdminLogsActorNullable do
  use Ecto.Migration

  # * The actor reference is `on_delete: :nilify_all`, which a NOT NULL column refuses:
  #   deleting an admin with entries in the log would fail. The entry stays, without its author.
  # * `inserted_at` to the microsecond: several actions in the same second kept no order.
  def change do
    alter table(:admin_logs) do
      modify :actor_id, :binary_id, null: true, from: {:binary_id, null: false}
      modify :inserted_at, :utc_datetime_usec, from: :naive_datetime
    end
  end
end
