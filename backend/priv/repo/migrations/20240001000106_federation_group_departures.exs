defmodule Dissonance.Repo.Migrations.FederationGroupDepartures do
  use Ecto.Migration

  # Who left a group, and its hub, while what an adder's home signed about it is still valid
  # (docs/federation.md 9.2): the group's id stays its hub's, and a statement from before
  # someone left doesn't bring them back.
  def change do
    create table(:federation_group_departures, primary_key: false) do
      add :conversation_id, :binary_id, null: false
      add :user_id, :binary_id, null: false
      add :hub_domain, :string, null: false
      # Unix seconds, as the statement's `at`.
      add :left_at, :bigint, null: false
    end

    create unique_index(:federation_group_departures, [:conversation_id, :user_id])
    create index(:federation_group_departures, [:left_at])
  end
end
