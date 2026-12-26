defmodule Dissonance.Repo.Migrations.TrialWarnedAt do
  use Ecto.Migration

  # When a server's owner was told its trial ends tomorrow, so they are told once
  # (Dissonance.Plans.trials_ending/0).
  def change do
    alter table(:servers) do
      add :trial_warned_at, :utc_datetime
    end
  end
end
