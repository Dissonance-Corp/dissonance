defmodule Dissonance.Accounts.PasswordToken do
  @moduledoc """
  One e-mailed link for setting a password (see `Dissonance.Accounts.PasswordRecovery`).
  Stores the SHA-256 of the token, never the token. Single use and short lived.
  """
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "password_tokens" do
    field :token_hash, :string
    field :purpose, :string
    field :email, :string
    field :expires_at, :utc_datetime
    field :used_at, :utc_datetime

    belongs_to :user, Dissonance.Accounts.User

    timestamps(updated_at: false, type: :utc_datetime)
  end
end
