defmodule Dissonance.Repo.Migrations.SignedDeviceLists do
  use Ecto.Migration

  # Device lists signed by the home instance (docs/federation.md 9.3): the card of someone of
  # another instance keeps the list as their home signed it, which a group's hub passes on to
  # its followers unchanged.
  def change do
    alter table(:users) do
      add :home_devices_signed, :map
    end
  end
end
