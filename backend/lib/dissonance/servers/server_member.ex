defmodule Dissonance.Servers.ServerMember do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "server_members" do
    field :nickname, :string
    field :joined_at, :utc_datetime
    # How they joined (nil for the owner, direct adds and members from before invites were tracked).
    field :invite_code, :string
    # Silenced by a moderator in this server's calls (see Dissonance.Voice.set_server_mute/3).
    field :voice_muted, :boolean, default: false
    # A platform admin inside without being seen (see Dissonance.Servers.enter_hidden/2).
    # Never cast: only server code sets it.
    field :hidden, :boolean, default: false
    # Timeout (Dissonance.Servers.timeout_member/4): until then they read but can't send,
    # react, vote or join calls. A past date is no timeout. Never cast.
    field :timed_out_until, :utc_datetime
    field :timeout_reason, :string

    belongs_to :server, Dissonance.Servers.Server
    belongs_to :user, Dissonance.Accounts.User
    belongs_to :invited_by, Dissonance.Accounts.User
    # The default role (@everyone) is implicit and never listed here.
    many_to_many :roles, Dissonance.Servers.Role,
      join_through: Dissonance.Servers.MemberRole,
      join_keys: [member_id: :id, role_id: :id],
      on_replace: :delete

    timestamps()
  end

  @required ~w(server_id user_id joined_at)a
  @optional ~w(nickname invite_code invited_by_id)a

  def changeset(member, attrs) do
    member
    |> cast(attrs, @required ++ @optional)
    |> validate_required(@required)
    |> assoc_constraint(:server)
    |> assoc_constraint(:user)
    |> unique_constraint([:server_id, :user_id])
  end
end
