defmodule Dissonance.AutoMod.Flag do
  @moduledoc """
  A message assisted moderation found wrong (`Dissonance.AutoMod`), waiting for the server's
  moderators. It keeps a copy of the message and of the few before it, taken when it was
  flagged, so editing or deleting it later doesn't change what they review.
  """
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  # From the rules: the owner's banned words, scam links, repeated messages, mass mentions.
  # From Claude: hate, harassment, threats, sexual content, self-harm, minors; "unclassified"
  # when it would not judge the message (it still goes to a person).
  @categories ~w(words scam spam mentions hate harassment threat sexual self_harm minors other unclassified)
  @severities ~w(low medium high)
  @actions ~w(dismiss delete timeout kick ban)

  def categories, do: @categories
  def severities, do: @severities
  def actions, do: @actions

  schema "mod_flags" do
    belongs_to :server, Dissonance.Servers.Server
    belongs_to :channel, Dissonance.Channels.Channel
    belongs_to :message, Dissonance.Messaging.Message
    belongs_to :author, Dissonance.Accounts.User
    field :content, :string
    field :context, {:array, :map}, default: []
    field :categories, {:array, :string}, default: []
    field :severity, :string
    field :reason, :string
    field :source, :string
    field :status, :string, default: "open"
    field :action, :string
    belongs_to :reviewed_by, Dissonance.Accounts.User
    field :reviewed_at, :utc_datetime

    # UTC, so the apps read the time right ("há 5 min", not hours off).
    timestamps(type: :utc_datetime)
  end

  def create_changeset(flag, attrs) do
    flag
    |> cast(attrs, ~w(server_id channel_id message_id author_id content context categories severity reason source)a)
    |> validate_required(~w(server_id channel_id content categories severity source)a)
    |> validate_subset(:categories, @categories)
    |> validate_inclusion(:severity, @severities)
    |> validate_inclusion(:source, ~w(rules ai))
    |> update_change(:reason, &(&1 && String.slice(&1, 0, 300)))
    |> unique_constraint(:message_id)
  end

  def resolve_changeset(flag, action, reviewer_id) do
    flag
    |> change(
      status: if(action == "dismiss", do: "dismissed", else: "actioned"),
      action: action,
      reviewed_by_id: reviewer_id,
      reviewed_at: DateTime.utc_now() |> DateTime.truncate(:second)
    )
    |> validate_inclusion(:action, @actions)
  end
end
