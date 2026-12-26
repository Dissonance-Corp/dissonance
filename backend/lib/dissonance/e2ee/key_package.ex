defmodule Dissonance.E2ee.KeyPackage do
  @moduledoc """
  A key package a device published: whoever takes it can add that device to a conversation
  while it is offline. The bytes are an MLS KeyPackage, which the server does not read.
  """

  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "e2ee_key_packages" do
    field :data, :binary
    field :last_resort, :boolean, default: false
    # For conversations hosted by another instance: the credential names this instance
    # (`user@domain/device`, docs/federation.md 9.3).
    field :federated, :boolean, default: false

    belongs_to :device, Dissonance.E2ee.Device

    timestamps(updated_at: false, type: :utc_datetime_usec)
  end
end
