defmodule Dissonance.Servers.Ban do
  @moduledoc "A user banned from a server: they cannot join it again through invites."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "server_bans" do
    belongs_to :server, Dissonance.Servers.Server
    belongs_to :user, Dissonance.Accounts.User
    belongs_to :banned_by, Dissonance.Accounts.User
    # Why, as written by whoever banned (optional).
    field :reason, :string

    timestamps(updated_at: false)
  end

  def changeset(ban, attrs) do
    ban
    |> cast(attrs, [:server_id, :user_id, :banned_by_id, :reason])
    |> validate_required([:server_id, :user_id])
    |> validate_length(:reason, max: 512)
    |> unique_constraint([:server_id, :user_id])
  end
end
