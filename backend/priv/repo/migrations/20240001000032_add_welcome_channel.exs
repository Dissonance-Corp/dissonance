defmodule Dissonance.Repo.Migrations.AddWelcomeChannel do
  use Ecto.Migration

  # Text channel that receives the automatic welcome messages. nil (or a deleted
  # channel) falls back to the server's "geral".
  def change do
    alter table(:servers) do
      add :welcome_channel_id, references(:channels, type: :binary_id, on_delete: :nilify_all)
    end
  end
end
