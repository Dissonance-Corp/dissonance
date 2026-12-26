defmodule Dissonance.Repo.Migrations.CalendarOwnEvents do
  use Ecto.Migration

  def change do
    # Events made in the calendar itself (not from a poll): no poll, no channel, no option, and
    # a description of their own.
    execute "ALTER TABLE calendar_events ALTER COLUMN poll_id DROP NOT NULL",
            "ALTER TABLE calendar_events ALTER COLUMN poll_id SET NOT NULL"

    execute "ALTER TABLE calendar_events ALTER COLUMN channel_id DROP NOT NULL",
            "ALTER TABLE calendar_events ALTER COLUMN channel_id SET NOT NULL"

    execute "ALTER TABLE calendar_events ALTER COLUMN option_text DROP NOT NULL",
            "ALTER TABLE calendar_events ALTER COLUMN option_text SET NOT NULL"

    alter table(:calendar_events) do
      add :description, :text
    end

    # Invited to an event and not answered yet: in their calendar as an invite, with no
    # reminders, until they accept (false) or refuse (`declined_at`).
    alter table(:calendar_attendees) do
      add :pending, :boolean, null: false, default: false
    end
  end
end
