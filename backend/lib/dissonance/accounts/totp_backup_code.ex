defmodule Dissonance.Accounts.TotpBackupCode do
  @moduledoc "One single-use backup code of two-factor sign-in, stored hashed (see `TwoFactor`)."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "totp_backup_codes" do
    field :code_hash, :string
    field :used_at, :utc_datetime

    belongs_to :user, Dissonance.Accounts.User

    timestamps(updated_at: false, type: :utc_datetime)
  end
end
