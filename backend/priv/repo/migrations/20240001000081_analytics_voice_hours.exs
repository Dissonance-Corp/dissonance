defmodule Dissonance.Repo.Migrations.AnalyticsVoiceHours do
  @moduledoc """
  Time in voice by local hour, for the BI's voice heatmap: seconds per day × server × hour
  (0–23, America/Sao_Paulo), filled by `Dissonance.Analytics.Rollup` from `voice_sessions`.
  No foreign keys, as in the other BI tables.
  """
  use Ecto.Migration

  def change do
    create table(:analytics_voice_hour_days, primary_key: false) do
      add :day, :date, primary_key: true
      add :server_id, :binary_id, primary_key: true
      add :hour, :smallint, primary_key: true
      add :seconds, :integer, null: false, default: 0
    end

    create index(:analytics_voice_hour_days, [:server_id, :day])
  end
end
