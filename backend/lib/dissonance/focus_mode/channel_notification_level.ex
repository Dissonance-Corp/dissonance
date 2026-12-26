defmodule Dissonance.FocusMode.ChannelNotificationLevel do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @levels ~w(all mentions none)

  schema "channel_notification_levels" do
    field :level, :string

    belongs_to :user, Dissonance.Accounts.User
    belongs_to :channel, Dissonance.Channels.Channel

    timestamps()
  end

  @doc """
  Levels that can be stored. No row: the server's level (`ServerNotificationSetting`), so
  "all" is only stored where the server's is another.
  """
  def levels, do: @levels

  def changeset(row, attrs) do
    row
    |> cast(attrs, [:user_id, :channel_id, :level])
    |> validate_required([:user_id, :channel_id, :level])
    |> validate_inclusion(:level, @levels)
    |> assoc_constraint(:user)
    |> assoc_constraint(:channel)
    |> unique_constraint([:user_id, :channel_id])
  end
end
