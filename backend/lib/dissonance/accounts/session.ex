defmodule Dissonance.Accounts.Session do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "sessions" do
    field :token_hash, :string
    field :expires_at, :utc_datetime
    field :user_agent, :string
    field :ip_address, :string
    # Last request or socket connection with this session (every few minutes at most).
    field :last_seen_at, :utc_datetime
    # The trusted device it was opened from (its `token_hash`), when there was one: ending
    # the session from elsewhere forgets that device too (`Accounts.DeviceChallenge`).
    field :device_hash, :string

    belongs_to :user, Dissonance.Accounts.User

    timestamps(updated_at: false)
  end

  @required ~w(user_id token_hash expires_at)a
  @optional ~w(user_agent ip_address device_hash)a

  def changeset(session, attrs) do
    session
    |> cast(attrs, @required ++ @optional)
    |> validate_required(@required)
    |> unique_constraint(:token_hash)
    |> assoc_constraint(:user)
  end
end
