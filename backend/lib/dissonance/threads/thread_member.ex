defmodule Dissonance.Threads.ThreadMember do
  @moduledoc "Someone in a thread: followed (notified) or not (see `Dissonance.Threads`)."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "thread_members" do
    field :followed, :boolean, default: true

    belongs_to :thread, Dissonance.Channels.Channel
    belongs_to :user, Dissonance.Accounts.User

    timestamps(type: :utc_datetime)
  end
end
