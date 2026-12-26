defmodule Dissonance.Repo.Migrations.PlatformOwners do
  use Ecto.Migration

  # The platform ladder (Dissonance.Accounts.PlatformRole): users.role is now
  # owner / admin / staff / member. The owner is chosen at startup
  # (Accounts.seed_first_admin/0); the project's own server had its owners set here once,
  # by e-mail, and the addresses were taken out before the code went public.
  def up, do: :ok

  # Back to admins, the top of the old ladder.
  def down do
    execute "UPDATE users SET role = 'admin' WHERE role = 'owner'"
  end
end
