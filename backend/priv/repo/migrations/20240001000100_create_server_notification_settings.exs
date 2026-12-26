defmodule Dissonance.Repo.Migrations.CreateServerNotificationSettings do
  use Ecto.Migration

  # What a member wants to hear from a whole server (Dissonance.FocusMode). No row means
  # every message, as before.
  def change do
    create table(:server_notification_settings, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :server_id, references(:servers, type: :binary_id, on_delete: :delete_all), null: false
      # Silenced since; null is not silenced. `muted_until` null: until turned back on.
      add :muted_at, :utc_datetime
      add :muted_until, :utc_datetime
      add :level, :string, null: false, default: "all"
      add :suppress_everyone, :boolean, null: false, default: false
      add :mute_events, :boolean, null: false, default: false
      add :mobile_push, :boolean, null: false, default: true

      timestamps()
    end

    create unique_index(:server_notification_settings, [:user_id, :server_id])
    create index(:server_notification_settings, [:server_id])
  end
end
