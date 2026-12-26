defmodule Dissonance.Accounts.PlatformRole do
  @moduledoc """
  The platform ladder (`users.role`), top to bottom:

    0. `"owner"`  – the owners of the platform, all equal. They give and take Admin.
                   Nobody becomes an owner through the app (see `Accounts.seed_first_admin/0`),
                   and no owner acts on another.
    1. `"admin"`  – full power in every server, enters them hidden, reads the team log,
                   manages sign-ups. Gives and takes Staff.
    2. `"staff"`  – support: sees the panel (statistics, users, server search, reports)
                   without any power inside servers.
    3. `"member"` – everyone else.

  One rule, like inside a server: an account acts only on accounts strictly below it, and
  only gives roles strictly below its own. Nobody acts on their own account or on an owner,
  and an admin never acts on another admin.

  The rung's powers need two-factor sign-in (R9, `effective/1`): without it a team account
  works as a member, so a leaked password alone never opens the panel or any server. The
  stored rung still protects the account from those below it.
  """

  alias Dissonance.Accounts.TwoFactor

  @ladder ~w(owner admin staff member)

  @doc "Every role, top to bottom."
  def all, do: @ladder

  @doc "Place on the ladder: 0 for the owner … 3 for a member (anything unknown counts as a member)."
  def rank("owner"), do: 0
  def rank("admin"), do: 1
  def rank("staff"), do: 2
  def rank(_), do: 3

  @doc "Part of the Dissonance team (owner, admin or staff): may open the admin panel."
  def team?(role), do: rank(role) <= 2

  @doc "Owner or admin: power in every server, hidden entry, team log, sign-ups."
  def admin?(role), do: rank(role) <= 1

  @doc """
  The rung whose powers `user` has right now: their own with two-factor sign-in on,
  `"member"` without it (R9).
  """
  def effective(%{role: role} = user), do: if(TwoFactor.enabled?(user), do: role, else: "member")
  def effective(_), do: "member"

  @doc "`admin?/1` for an account, counting two-factor (`effective/1`)."
  def admin_now?(user), do: admin?(effective(user))

  @doc """
  Whether `actor` may act on `target` (disconnect them, later suspend them): a team member
  strictly above the target, never on themselves. The actor's rung counts only with
  two-factor on (`effective/1`); the target's is the stored one.
  """
  def can_act_on?(%{id: id}, %{id: id}), do: false

  def can_act_on?(actor, %{role: target}) do
    mine = effective(actor)
    team?(mine) and rank(mine) < rank(target)
  end

  @doc """
  Whether `actor` may give `target` the role `new`: `:ok`, or
  `{:error, :self | :invalid_role | :forbidden | :hierarchy}`.

  Only owners and admins (with two-factor on) change roles, only on accounts below them,
  and only to roles below their own (so "owner" is never given through the app).
  """
  def check_change(actor, target, new) do
    mine = effective(actor)

    cond do
      actor.id == target.id -> {:error, :self}
      new not in @ladder -> {:error, :invalid_role}
      not admin?(mine) -> {:error, :forbidden}
      rank(mine) >= rank(target.role) -> {:error, :hierarchy}
      rank(new) <= rank(mine) -> {:error, :hierarchy}
      true -> :ok
    end
  end
end
