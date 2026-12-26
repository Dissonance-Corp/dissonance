defmodule Dissonance.Repo.Migrations.AddMuteUntilAndNotificationLevels do
  use Ecto.Migration

  def change do
    # A silence can now end by itself ("por 1 hora"); null keeps it until the user
    # turns the channel back on, as before.
    alter table(:channel_mutes) do
      add :muted_until, :utc_datetime
    end

    # What a user wants to hear from a channel: "mentions" (only messages that
    # mention them or @everyone/@here) or "none". No row means every message.
    create table(:channel_notification_levels, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :channel_id, references(:channels, type: :binary_id, on_delete: :delete_all), null: false
      add :level, :string, null: false

      timestamps()
    end

    create unique_index(:channel_notification_levels, [:user_id, :channel_id])
    create index(:channel_notification_levels, [:channel_id])
  end
end
