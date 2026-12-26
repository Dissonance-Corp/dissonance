defmodule Dissonance.FocusMode.ChannelMute do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "channel_mutes" do
    field :muted_at, :utc_datetime
    # When the silence ends by itself; nil = until the user turns it back on.
    field :muted_until, :utc_datetime

    belongs_to :user, Dissonance.Accounts.User
    belongs_to :channel, Dissonance.Channels.Channel

    timestamps(updated_at: false)
  end

  def changeset(mute, attrs) do
    mute
    |> cast(attrs, [:user_id, :channel_id, :muted_at, :muted_until])
    |> validate_required([:user_id, :channel_id, :muted_at])
    |> assoc_constraint(:user)
    |> assoc_constraint(:channel)
    |> unique_constraint([:user_id, :channel_id])
  end
end
