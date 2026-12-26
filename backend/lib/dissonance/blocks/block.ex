defmodule Dissonance.Blocks.Block do
  @moduledoc "`blocker` blocked `blocked` (see `Dissonance.Blocks`)."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "user_blocks" do
    belongs_to :blocker, Dissonance.Accounts.User
    belongs_to :blocked, Dissonance.Accounts.User

    timestamps(updated_at: false, type: :utc_datetime)
  end
end
