defmodule Dissonance.Repo.Migrations.ServerTrial do
  use Ecto.Migration

  # The trial (docs/hosting-plans.md, section 4): a new server can spend its first days as
  # a paid one, with up to 20 members, when its owner wants. `days` is how long it lasts.
  def up do
    alter table(:servers) do
      add :trial_ends_at, :utc_datetime
    end

    execute("""
    INSERT INTO plans (key, limits, inserted_at, updated_at)
    VALUES ('trial', '{"members": 20, "days": 3}', now(), now())
    """)
  end

  def down do
    execute("UPDATE servers SET plan = 'free' WHERE plan = 'trial'")
    execute("DELETE FROM plans WHERE key = 'trial'")

    alter table(:servers) do
      remove :trial_ends_at
    end
  end
end
