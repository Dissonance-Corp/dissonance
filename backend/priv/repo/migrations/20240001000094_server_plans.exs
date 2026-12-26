defmodule Dissonance.Repo.Migrations.ServerPlans do
  use Ecto.Migration

  # Hosting plans (docs/hosting-plans.md, step 1):
  # * plans: what each plan limits. A key that is missing is not limited by that plan.
  # * servers.plan: every server that exists now is "legacy" (no new limits, ever);
  #   servers.seats: the members a paid server may have, set by billing.
  # Nothing here limits anyone while BILLING is off (Dissonance.Plans).
  def up do
    create table(:plans, primary_key: false) do
      add :key, :string, primary_key: true
      add :limits, :map, null: false, default: %{}

      timestamps()
    end

    alter table(:servers) do
      add :plan, :string, null: false, default: "legacy"
      add :seats, :integer, null: false, default: 0
    end

    execute("""
    INSERT INTO plans (key, limits, inserted_at, updated_at) VALUES
      ('legacy', '{}', now(), now()),
      ('paid', '{}', now(), now()),
      ('free', '{
        "members": 20,
        "text_channels": 3,
        "voice_channels": 3,
        "messages_shown": 10000,
        "emojis": 10,
        "stickers": 10,
        "sounds": 10,
        "gif_searches_per_day": 20,
        "owned_servers": 3,
        "custom_cover": false,
        "clips": false
      }', now(), now())
    """)
  end

  def down do
    alter table(:servers) do
      remove :plan
      remove :seats
    end

    drop table(:plans)
  end
end
