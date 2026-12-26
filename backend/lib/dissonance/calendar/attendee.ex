defmodule Dissonance.Calendar.Attendee do
  @moduledoc """
  Someone with the event in their calendar (or who took it out: `declined_at`). `pending`:
  invited and not answered yet.
  """
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "calendar_attendees" do
    field :pending, :boolean, default: false
    field :declined_at, :utc_datetime
    field :reminded_day_at, :utc_datetime
    field :reminded_soon_at, :utc_datetime

    belongs_to :event, Dissonance.Calendar.Event
    belongs_to :user, Dissonance.Accounts.User

    timestamps(type: :utc_datetime)
  end
end
