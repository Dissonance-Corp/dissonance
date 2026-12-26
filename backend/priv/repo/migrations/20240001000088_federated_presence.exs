defmodule Dissonance.Repo.Migrations.FederatedPresence do
  use Ecto.Migration

  # Status across instances (docs/federation.md section 10): a person can stop showing their
  # status to friends on other instances.
  def change do
    alter table(:users) do
      add :federated_presence, :boolean, null: false, default: true
    end
  end
end
