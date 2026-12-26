defmodule Dissonance.Repo.Migrations.SessionLastSeen do
  use Ecto.Migration

  # Settings › Sessions shows when each signed-in device was last used.
  # Written at most every few minutes (see Accounts.get_user_by_session_token/1).
  def change do
    alter table(:sessions) do
      add :last_seen_at, :utc_datetime
    end
  end
end
