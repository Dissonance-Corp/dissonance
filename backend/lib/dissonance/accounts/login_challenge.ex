defmodule Dissonance.Accounts.LoginChallenge do
  @moduledoc "One pending \"type the e-mailed code\" step (see `DeviceChallenge`)."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "login_challenges" do
    field :code_hash, :string
    # "email": the code was e-mailed (new device); "totp": the authenticator app's code.
    field :kind, :string, default: "email"
    field :binding_hash, :string
    field :attempts, :integer, default: 0
    field :expires_at, :utc_datetime
    field :used_at, :utc_datetime

    belongs_to :user, Dissonance.Accounts.User

    timestamps(updated_at: false, type: :utc_datetime)
  end
end
