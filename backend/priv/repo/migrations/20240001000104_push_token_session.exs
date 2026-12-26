defmodule Dissonance.Repo.Migrations.PushTokenSession do
  use Ecto.Migration

  # The session that registered a phone's push token. When that session ends, however it
  # ends, the row goes with it (the foreign key), so a phone signed out from elsewhere stops
  # getting message previews. Null for tokens from before this: see Dissonance.Push.
  def change do
    alter table(:push_tokens) do
      add :session_id, references(:sessions, type: :binary_id, on_delete: :delete_all)
    end

    create index(:push_tokens, [:session_id])
  end
end
