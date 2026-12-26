defmodule Dissonance.Servers.MemberRole do
  @moduledoc "Join row: a server member holds a role. The default role (@everyone) is implicit and never stored."
  use Ecto.Schema

  @primary_key false
  @foreign_key_type :binary_id

  schema "member_roles" do
    belongs_to :member, Dissonance.Servers.ServerMember
    belongs_to :role, Dissonance.Servers.Role
  end
end
