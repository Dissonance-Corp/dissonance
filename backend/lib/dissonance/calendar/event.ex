defmodule Dissonance.Calendar.Event do
  @moduledoc """
  A moment in people's calendars: the most voted date of a poll that ended (`poll_id`), or an
  event someone made in their calendar and invited people to (no poll: `scope` "personal").
  """
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "calendar_events" do
    field :title, :string
    field :option_text, :string
    field :description, :string
    field :starts_at, :utc_datetime
    field :scope, :string
    field :channel_id, :binary_id

    belongs_to :poll, Dissonance.Polls.Poll
    belongs_to :option, Dissonance.Polls.Option
    belongs_to :author, Dissonance.Accounts.User
    # Everyone in this server is invited (an attendee row only once they answer).
    belongs_to :invited_server, Dissonance.Servers.Server
    has_many :attendees, Dissonance.Calendar.Attendee, preload_order: [asc: :inserted_at]

    timestamps(type: :utc_datetime)
  end
end
