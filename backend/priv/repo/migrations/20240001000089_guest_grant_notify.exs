defmodule Dissonance.Repo.Migrations.GuestGrantNotify do
  use Ecto.Migration

  # Notifications from other instances (docs/federation.md section 10): someone mentioned in
  # a server on an instance they visit is notified by their home, only when they turned it on
  # for that instance.
  def change do
    alter table(:federation_guest_grants) do
      add :notify, :boolean, null: false, default: false
    end
  end
end
