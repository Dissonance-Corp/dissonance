defmodule Dissonance.Inbox.Item do
  @moduledoc "One line of a person's inbox (`Dissonance.Inbox`)."

  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @kinds ~w(mention reply reminder calendar friend_request friend_accepted nudge billing)

  schema "inbox_items" do
    belongs_to :user, Dissonance.Accounts.User
    field :kind, :string
    field :message_id, :binary_id
    field :channel_id, :binary_id
    field :data, :map, default: %{}
    field :read_at, :utc_datetime

    timestamps(updated_at: false, type: :utc_datetime_usec)
  end

  def kinds, do: @kinds
end
