defmodule Dissonance.Repo.Migrations.FederatedFriendRequests do
  use Ecto.Migration

  # Friends across instances (docs/federation.md section 8): a person can turn off friend
  # requests from other instances (then they can't be found from there either).
  def change do
    alter table(:users) do
      add :federated_requests, :boolean, null: false, default: true
    end
  end
end
