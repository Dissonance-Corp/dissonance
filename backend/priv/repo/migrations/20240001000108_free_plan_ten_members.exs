defmodule Dissonance.Repo.Migrations.FreePlanTenMembers do
  use Ecto.Migration

  # The free plan takes 10 members instead of 20 (docs/hosting-plans.md, section 3). Only
  # where the number is still the one it came with: an operator may have set their own.
  def up, do: change_members(20, 10)
  def down, do: change_members(10, 20)

  defp change_members(from, to) do
    execute("""
    UPDATE plans SET limits = jsonb_set(limits, '{members}', '#{to}'), updated_at = now()
    WHERE key = 'free' AND limits->'members' = '#{from}'::jsonb
    """)
  end
end
