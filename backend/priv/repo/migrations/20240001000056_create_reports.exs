defmodule Dissonance.Repo.Migrations.CreateReports do
  use Ecto.Migration

  # Reports of direct messages. Nobody on the team reads DMs: the person who received
  # something reports it, and the report keeps a copy of that message and the ones before
  # it (`messages`), which the team sees in the admin panel. Opening and resolving a
  # report go to the admin log.
  def change do
    create table(:reports, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :reporter_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :reported_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :conversation_id, references(:direct_conversations, type: :binary_id, on_delete: :nilify_all)
      # The reported message (kept as a plain id: the copy in `messages` outlives it).
      add :message_id, :binary_id, null: false
      add :reason, :text
      add :messages, {:array, :map}, null: false, default: []
      # open | resolved
      add :status, :string, null: false, default: "open"
      add :resolved_by_id, references(:users, type: :binary_id, on_delete: :nilify_all)
      add :resolved_at, :utc_datetime

      timestamps(type: :utc_datetime_usec)
    end

    create index(:reports, [:status, :inserted_at])

    # One open report per person per message: reporting it again changes nothing.
    create unique_index(:reports, [:reporter_id, :message_id],
             where: "status = 'open'",
             name: :reports_open_per_message
           )
  end
end
