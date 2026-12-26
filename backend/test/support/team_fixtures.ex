defmodule Dissonance.TeamFixtures do
  @moduledoc """
  Team accounts (owner, admin, staff) only have their powers with two-factor sign-in on
  (R9, `Dissonance.Accounts.PlatformRole.effective/1`). Test helpers that make one pass it
  through `team_ready/1`.
  """

  alias Dissonance.Repo
  alias Dissonance.Accounts.{Totp, User}

  @doc "Turns two-factor on for `user` (with a secret nobody reads)."
  def two_factor_on(%User{} = user) do
    user
    |> Ecto.Changeset.change(
      totp_secret: Totp.encrypt(Totp.new_secret()),
      totp_enabled_at: DateTime.utc_now() |> DateTime.truncate(:second)
    )
    |> Repo.update!()
  end

  @doc "`two_factor_on/1` for a team account; a member comes back as it is."
  def team_ready(%User{role: "member"} = user), do: user
  def team_ready(%User{} = user), do: two_factor_on(user)
end
