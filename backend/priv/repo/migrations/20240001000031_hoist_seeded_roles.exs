defmodule Dissonance.Repo.Migrations.HoistSeededRoles do
  use Ecto.Migration

  # The member list used to group Owner/Admin/Moderator by name; it now groups by the
  # "exibir separado" (hoist) flag, so turn it on for the seeded roles to keep the same look.
  def up do
    execute "UPDATE roles SET hoist = true WHERE NOT is_default AND name IN ('Owner', 'Admin', 'Moderator')"
  end

  def down, do: :ok
end
