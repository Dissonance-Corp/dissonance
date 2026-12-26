defmodule Dissonance.Repo.Migrations.AddShowWowStatus do
  use Ecto.Migration

  # Opt-in: the rail shows whether WoW Forever is up only for those who turn it on.
  def change do
    alter table(:users) do
      add :show_wow_status, :boolean, default: false, null: false
    end
  end
end
