defmodule Dissonance.Repo.Migrations.SessionDevice do
  use Ecto.Migration

  # The trusted device a session was opened from (`trusted_devices.token_hash`), so that
  # signing a session out also forgets its device (Dissonance.Accounts.DeviceChallenge).
  # Null for sessions from before this, and for sign-ins that involve no trusted device
  # (Google, a native app that didn't ask to be trusted, a server with no e-mail).
  def change do
    alter table(:sessions) do
      add :device_hash, :string
    end
  end
end
