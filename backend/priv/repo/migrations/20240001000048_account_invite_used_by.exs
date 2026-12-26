defmodule Dissonance.Repo.Migrations.AccountInviteUsedBy do
  use Ecto.Migration

  # Sign-up invites record who used them and when (a single-use invite -- the
  # default -- has exactly one user), and the database itself refuses an invite
  # used more often than allowed, whatever the application does.
  def change do
    alter table(:account_invites) do
      add :used_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :used_at, :utc_datetime
    end

    # NOT VALID: rows written before this migration are not re-checked, new ones are.
    create constraint(:account_invites, :uses_within_max,
             check: "uses <= max_uses",
             validate: false
           )
  end
end
