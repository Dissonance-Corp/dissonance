defmodule Dissonance.Repo.Migrations.BansReasonAndTimeouts do
  use Ecto.Migration

  # Moderation:
  #   server_bans.reason             -- why, written by whoever banned (optional).
  #   server_members.timed_out_until -- until then the member reads but can't send, react,
  #                                     vote or join the server's calls. Past (or null) is
  #                                     no timeout: it ends on its own, no job clears it.
  #   server_members.timeout_reason  -- why (optional).
  def change do
    alter table(:server_bans) do
      add :reason, :text
    end

    alter table(:server_members) do
      add :timed_out_until, :utc_datetime
      add :timeout_reason, :text
    end
  end
end
