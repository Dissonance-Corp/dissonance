defmodule Dissonance.Repo.Migrations.CalendarServerInvites do
  use Ecto.Migration

  def change do
    # An event made in the calendar can invite a whole server: one row here, not one per
    # member. A member gets an attendee row only once they answer; whoever joins the server
    # later is invited too. A deleted server leaves the event, with the answers it got.
    alter table(:calendar_events) do
      add :invited_server_id, references(:servers, type: :binary_id, on_delete: :nilify_all)
    end

    create index(:calendar_events, [:invited_server_id])
  end
end
