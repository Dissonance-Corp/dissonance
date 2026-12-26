defmodule Dissonance.Repo.Migrations.VoiceSessions do
  @moduledoc """
  Time spent in voice calls, for the admin BI.

  `voice_sessions` has one row per stay of one person in one voice room, opened and closed by
  LiveKit's webhooks (`Dissonance.Analytics.VoiceSessions`). `analytics_voice_days` is its daily
  aggregate (seconds per day × channel × person), filled by `Dissonance.Analytics.Rollup`.
  No foreign keys, as in the other BI tables: history outlives a deleted channel or person.
  """
  use Ecto.Migration

  def change do
    create table(:voice_sessions, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, :binary_id, null: false
      add :channel_id, :binary_id, null: false
      add :server_id, :binary_id, null: false
      # LiveKit's id of this stay in the room: the key the "left" event closes.
      add :participant_sid, :string, null: false
      add :joined_at, :utc_datetime, null: false
      add :left_at, :utc_datetime
    end

    create unique_index(:voice_sessions, [:participant_sid])
    create index(:voice_sessions, [:joined_at])
    # The open ones: few, looked up by every "left" and "room finished".
    create index(:voice_sessions, [:channel_id], where: "left_at IS NULL", name: :voice_sessions_open_index)

    create table(:analytics_voice_days, primary_key: false) do
      add :day, :date, primary_key: true
      add :channel_id, :binary_id, primary_key: true
      add :user_id, :binary_id, primary_key: true
      add :server_id, :binary_id, null: false
      add :seconds, :integer, null: false, default: 0
    end

    create index(:analytics_voice_days, [:server_id, :day])
  end
end
