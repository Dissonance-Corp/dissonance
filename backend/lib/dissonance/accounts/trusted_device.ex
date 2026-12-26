defmodule Dissonance.Accounts.TrustedDevice do
  @moduledoc "A device that already proved it holds the account's mailbox (see `DeviceChallenge`)."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "trusted_devices" do
    field :token_hash, :string
    field :user_agent, :string
    field :expires_at, :utc_datetime

    belongs_to :user, Dissonance.Accounts.User

    timestamps(updated_at: false, type: :utc_datetime)
  end
end
