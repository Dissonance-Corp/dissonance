defmodule Dissonance.Channels.Channel do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  # "polls" is a channel that lists the server's polls instead of chat messages. "thread"
  # is a side conversation off a message (Dissonance.Threads): never in the channel list,
  # and only made by Threads.create/3, not through this changeset.
  @valid_types ~w(text voice polls)

  schema "channels" do
    field :name, :string
    field :type, :string, default: "text"
    field :topic, :string
    field :position, :integer, default: 0
    field :slowmode_seconds, :integer, default: 0
    # The server's "geral" channel: always present, never renamed or deleted. Set only on insert.
    field :is_default, :boolean, default: false
    # Threads only (Dissonance.Threads).
    field :archived_at, :utc_datetime
    belongs_to :parent_channel, Dissonance.Channels.Channel
    belongs_to :parent_message, Dissonance.Messaging.Message
    belongs_to :starter, Dissonance.Accounts.User

    belongs_to :server, Dissonance.Servers.Server
    belongs_to :category, Dissonance.Channels.Category
    has_many :messages, Dissonance.Messaging.Message

    timestamps()
  end

  @required ~w(name server_id type)a
  @optional ~w(category_id topic position slowmode_seconds)a

  def changeset(channel, attrs) do
    channel
    |> cast(attrs, @required ++ @optional)
    |> Dissonance.Names.tame_change(:name)
    |> validate_required(@required)
    |> validate_length(:name, min: 1, max: 100)
    |> validate_inclusion(:type, @valid_types)
    |> validate_number(:slowmode_seconds, greater_than_or_equal_to: 0, less_than_or_equal_to: 21600)
    |> assoc_constraint(:server)
    |> assoc_constraint(:category)
    |> validate_default_name()
  end

  defp validate_default_name(changeset) do
    # Only renames are refused: creating the default channel sets its name.
    if changeset.data.is_default and changeset.data.__meta__.state == :loaded and
         get_change(changeset, :name) do
      add_error(changeset, :name, "default_channel")
    else
      changeset
    end
  end
end
