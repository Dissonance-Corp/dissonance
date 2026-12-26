defmodule Dissonance.Repo.Migrations.AddVoiceMutedToServerMembers do
  use Ecto.Migration

  def change do
    # Silenced by a moderator in this server's calls: the microphone stays off for
    # everyone until a moderator lifts it, even after leaving and joining again.
    alter table(:server_members) do
      add :voice_muted, :boolean, null: false, default: false
    end
  end
end
