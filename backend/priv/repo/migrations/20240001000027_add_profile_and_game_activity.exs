defmodule Dissonance.Repo.Migrations.AddProfileAndGameActivity do
  use Ecto.Migration

  def change do
    alter table(:users) do
      add :bio, :string, size: 300
      add :banner_color, :string, size: 7
      # Game activity is opt-in: nothing is collected or shown until the user turns it on.
      add :show_game_activity, :boolean, default: false, null: false
    end

    # Time played per game, reported by the desktop app while the user has sharing enabled.
    create table(:user_games, primary_key: false) do
      add :id, :binary_id, primary_key: true
      add :user_id, references(:users, type: :binary_id, on_delete: :delete_all), null: false
      add :name, :string, size: 80, null: false
      add :total_seconds, :integer, default: 0, null: false
      add :last_seen_at, :utc_datetime, null: false

      timestamps()
    end

    create unique_index(:user_games, [:user_id, :name])
    create index(:user_games, [:user_id, :total_seconds])
  end
end
