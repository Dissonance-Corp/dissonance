defmodule Dissonance.Repo.Migrations.AnalyticsRollups do
  @moduledoc """
  Daily aggregates for the admin BI (`Dissonance.Analytics.Rollup`), so the dashboard reads a few
  small tables instead of counting the raw messages on every load.

  No foreign keys on purpose: a deleted channel, server or user keeps its history in the numbers.
  The `inserted_at` indexes let the rollup read one day of each source table.
  """
  use Ecto.Migration

  # `CREATE INDEX CONCURRENTLY` cannot run inside a transaction: the big tables stay writable
  # while their index is built. Everything here is idempotent, so a half-run migration can rerun.
  @disable_ddl_transaction true
  @disable_migration_lock true

  def up do
    # Messages per channel per (local) day.
    create_if_not_exists table(:analytics_channel_days, primary_key: false) do
      add :day, :date, primary_key: true
      add :channel_id, :binary_id, primary_key: true
      add :server_id, :binary_id, null: false
      add :messages, :integer, null: false, default: 0
    end

    create_if_not_exists index(:analytics_channel_days, [:server_id, :day])

    # Who wrote, where, and how much, per day. `scope_id` is the server, or a fixed id for direct
    # messages (`Dissonance.Analytics.Rollup.dm_scope/0`). Active users = distinct `user_id`.
    create_if_not_exists table(:analytics_user_days, primary_key: false) do
      add :day, :date, primary_key: true
      add :scope_id, :binary_id, primary_key: true
      add :user_id, :binary_id, primary_key: true
      add :messages, :integer, null: false, default: 0
    end

    create_if_not_exists index(:analytics_user_days, [:scope_id, :day])

    # Messages per hour of the (local) day: the weekday × hour heatmap.
    create_if_not_exists table(:analytics_hour_days, primary_key: false) do
      add :day, :date, primary_key: true
      add :scope_id, :binary_id, primary_key: true
      add :hour, :smallint, primary_key: true
      add :messages, :integer, null: false, default: 0
    end

    # People who joined each server per day.
    create_if_not_exists table(:analytics_server_days, primary_key: false) do
      add :day, :date, primary_key: true
      add :server_id, :binary_id, primary_key: true
      add :joins, :integer, null: false, default: 0
    end

    # Platform-wide numbers that belong to no server.
    create_if_not_exists table(:analytics_global_days, primary_key: false) do
      add :day, :date, primary_key: true
      add :direct_messages, :integer, null: false, default: 0
      add :signups, :integer, null: false, default: 0
    end

    # How far back the history has been rolled up (see the rollup's backfill).
    create_if_not_exists table(:analytics_rollup_state, primary_key: false) do
      add :key, :string, primary_key: true
      add :day, :date
    end

    create_if_not_exists index(:messages, [:inserted_at], concurrently: true)
    create_if_not_exists index(:direct_messages, [:inserted_at], concurrently: true)
    create_if_not_exists index(:users, [:inserted_at], concurrently: true)
    create_if_not_exists index(:server_members, [:inserted_at], concurrently: true)
  end

  def down do
    drop_if_exists index(:server_members, [:inserted_at], concurrently: true)
    drop_if_exists index(:users, [:inserted_at], concurrently: true)
    drop_if_exists index(:direct_messages, [:inserted_at], concurrently: true)
    drop_if_exists index(:messages, [:inserted_at], concurrently: true)
    drop_if_exists table(:analytics_rollup_state)
    drop_if_exists table(:analytics_global_days)
    drop_if_exists table(:analytics_server_days)
    drop_if_exists table(:analytics_hour_days)
    drop_if_exists table(:analytics_user_days)
    drop_if_exists table(:analytics_channel_days)
  end
end
