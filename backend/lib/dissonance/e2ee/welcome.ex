defmodule Dissonance.E2ee.Welcome do
  @moduledoc """
  A welcome message waiting for a device: a commit added it to a conversation's group, and
  with this it joins. It is kept until the device says it has it.
  """

  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "e2ee_welcomes" do
    field :generation, :integer
    field :seq, :integer
    field :data, :binary

    belongs_to :conversation, Dissonance.DirectMessaging.Conversation
    belongs_to :device, Dissonance.E2ee.Device

    timestamps(updated_at: false, type: :utc_datetime_usec)
  end
end
