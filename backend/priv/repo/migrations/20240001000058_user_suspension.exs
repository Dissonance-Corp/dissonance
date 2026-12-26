defmodule Dissonance.Repo.Migrations.UserSuspension do
  use Ecto.Migration

  # A suspended account (Accounts.suspend/2) can't sign in, its sessions are gone and its
  # websocket and calls are cut. Undone by setting it back to null (Accounts.unsuspend/2).
  def change do
    alter table(:users) do
      add :suspended_at, :utc_datetime
    end
  end
end
