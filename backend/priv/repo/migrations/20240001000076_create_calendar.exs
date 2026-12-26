defmodule Dissonance.Repo.Migrations.CreateCalendar do
  use Ecto.Migration

  def change do
    # A poll option can be a moment ("Sábado, 21/11 às 18:00"): when the poll ends, the
    # dated option with the most votes goes into its voters' calendars.
    alter table(:poll_options) do
      add :starts_at, :utc_datetime
    end

    # When the poll's end was handled (an event made, or none), so it happens once.
    alter table(:polls) do
      add :scheduled_at, :utc_datetime
    end

    create table(:calendar_events, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :poll_id, references(:polls, type: :binary_id, on_delete: :delete_all), null: false
      add :option_id, references(:poll_options, type: :binary_id, on_delete: :nilify_all)
      add :author_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :title, :string, null: false
      add :option_text, :string, null: false
      add :starts_at, :utc_datetime, null: false
      add :scope, :string, null: false
      add :channel_id, :binary_id, null: false

      timestamps()
    end

    create unique_index(:calendar_events, [:poll_id])
    create index(:calendar_events, [:starts_at])

    create table(:calendar_attendees, primary_key: false) do
      add :id, :binary_id, primary_key: true

      add :event_id, references(:calendar_events, type: :binary_id, on_delete: :delete_all),
        null: false

      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      # Took it out of their calendar ("não vou mais").
      add :declined_at, :utc_datetime
      # The reminders already sent: a day before, and right before.
      add :reminded_day_at, :utc_datetime
      add :reminded_soon_at, :utc_datetime

      timestamps()
    end

    create unique_index(:calendar_attendees, [:event_id, :user_id])
    create index(:calendar_attendees, [:user_id])
  end
end
