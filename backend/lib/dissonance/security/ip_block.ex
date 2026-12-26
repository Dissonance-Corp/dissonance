defmodule Dissonance.Security.IpBlock do
  @moduledoc "An address an admin blocked (`Dissonance.Security.block/4`): until a time, or until unblocked."

  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "ip_blocks" do
    field :ip, :string
    # nil: until an admin unblocks it.
    field :until, :utc_datetime
    field :reason, :string, default: ""

    belongs_to :blocked_by, Dissonance.Accounts.User

    timestamps(type: :utc_datetime)
  end

  def changeset(block, attrs) do
    block
    |> cast(attrs, [:ip, :until, :reason, :blocked_by_id])
    |> validate_required([:ip])
    |> validate_length(:reason, max: 200)
    |> unique_constraint(:ip)
  end
end
