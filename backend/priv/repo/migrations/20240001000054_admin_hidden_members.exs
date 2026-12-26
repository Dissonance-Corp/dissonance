defmodule Dissonance.Repo.Migrations.AdminHiddenMembers do
  use Ecto.Migration

  # Platform admins can enter any server without being seen: their membership is
  # flagged `hidden` (left out of the member list and of other members' presence, no
  # welcome message). Entering and leaving go to the admin log (admin_logs).
  def change do
    alter table(:server_members) do
      add :hidden, :boolean, null: false, default: false
    end
  end
end
