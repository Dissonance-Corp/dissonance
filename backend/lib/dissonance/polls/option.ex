defmodule Dissonance.Polls.Option do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "poll_options" do
    field :text, :string
    field :position, :integer, default: 0
    # A moment ("Sábado, 21/11 às 18:00"): the winner of a poll that ends goes into calendars.
    field :starts_at, :utc_datetime

    belongs_to :poll, Dissonance.Polls.Poll
    belongs_to :suggested_by, Dissonance.Accounts.User

    timestamps(updated_at: false)
  end

  def changeset(option, attrs) do
    option
    |> cast(attrs, [:text, :position, :poll_id, :suggested_by_id, :starts_at])
    |> update_change(:text, &String.trim/1)
    |> validate_required([:text, :poll_id])
    |> validate_length(:text, min: 1, max: 100)
    |> assoc_constraint(:poll)
  end
end
