defmodule Dissonance.E2ee.Event do
  @moduledoc """
  One item of an encrypted conversation's sequence: a message, an edit, a commit or a
  proposal, as the bytes the sender's app produced. The server orders them and reads none.
  """

  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @kinds ~w(message edit commit proposal)

  schema "e2ee_events" do
    field :generation, :integer
    field :seq, :integer
    field :kind, :string
    field :epoch, :integer
    field :data, :binary
    field :sender_device_id, :binary_id

    belongs_to :conversation, Dissonance.DirectMessaging.Conversation
    belongs_to :sender, Dissonance.Accounts.User
    belongs_to :message, Dissonance.DirectMessaging.DirectMessage

    timestamps(updated_at: false, type: :utc_datetime_usec)
  end

  def kinds, do: @kinds
end
