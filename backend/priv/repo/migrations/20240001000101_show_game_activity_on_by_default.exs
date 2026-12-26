defmodule Dissonance.Repo.Migrations.ShowGameActivityOnByDefault do
  use Ecto.Migration

  # A new account shows what it is playing (it can be turned off in the profile settings).
  # Accounts that exist keep what they have: for some, off was a choice.
  def change do
    alter table(:users) do
      modify :show_game_activity, :boolean,
        default: true,
        null: false,
        from: {:boolean, default: false, null: false}
    end
  end
end
