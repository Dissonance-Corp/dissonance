defmodule Dissonance.Repo.Migrations.AddInviteToMembers do
  use Ecto.Migration

  # How the member joined: the invite code used and who created it. The code is
  # copied (not referenced) so it survives the invite being revoked. Members who
  # joined before this migration have both as nil.
  def change do
    alter table(:server_members) do
      add :invite_code, :string
      add :invited_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
    end
  end
end
