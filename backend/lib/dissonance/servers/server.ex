defmodule Dissonance.Servers.Server do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "servers" do
    field :name, :string
    field :description, :string
    field :icon_url, :string
    # Cover gradient, start and end colour ("#RRGGBB"); nil = the default cover.
    field :banner_from, :string
    field :banner_to, :string
    # Assisted moderation (`Dissonance.AutoMod`): on, and the owner's banned words.
    field :automod_enabled, :boolean, default: false
    field :automod_words, {:array, :string}, default: []
    # People from other instances may join by invite (docs/federation.md section 7.2).
    field :allow_guests, :boolean, default: true
    # Hosting plan (`Dissonance.Plans`): "legacy", "free", "trial" or "paid", and the members a paid
    # server may have. Never taken from a request: see `plan_changeset/2`.
    field :plan, :string, default: "legacy"
    field :seats, :integer, default: 0
    # When the trial ends (or ended): a server has one, chosen at its creation.
    field :trial_ends_at, :utc_datetime
    # When the owner was told the trial ends tomorrow (`Dissonance.Plans.trials_ending/0`).
    field :trial_warned_at, :utc_datetime

    belongs_to :owner, Dissonance.Accounts.User
    # Where welcome messages go; nil = the "geral" channel. Set via Servers.set_welcome_channel/2.
    belongs_to :welcome_channel, Dissonance.Channels.Channel
    has_many :roles, Dissonance.Servers.Role
    has_many :server_members, Dissonance.Servers.ServerMember
    has_many :members, through: [:server_members, :user]
    has_many :channel_categories, Dissonance.Channels.Category
    has_many :channels, Dissonance.Channels.Channel
    has_many :invites, Dissonance.Servers.Invite

    timestamps()
  end

  @required ~w(name owner_id)a
  @optional ~w(description icon_url banner_from banner_to allow_guests)a

  def changeset(server, attrs) do
    server
    |> cast(attrs, @required ++ @optional)
    |> Dissonance.Names.tame_change(:name)
    |> validate_required(@required)
    |> validate_length(:name, min: 2, max: 100)
    |> validate_format(:banner_from, ~r/\A#[0-9a-fA-F]{6}\z/)
    |> validate_format(:banner_to, ~r/\A#[0-9a-fA-F]{6}\z/)
    # Like a group's icon: a picture uploaded here. Any address was taken, and every app that
    # showed the server (in the rail, an invite, the admin panel) fetched it.
    |> validate_format(:icon_url, ~r{\A/uploads/[A-Za-z0-9._-]+\z},
      message: "must be a picture uploaded to this server"
    )
    |> assoc_constraint(:owner)
  end

  @doc "The hosting plan and its seats, as billing sets them (`Dissonance.Plans.set_plan/3`)."
  def plan_changeset(server, attrs) do
    server
    |> cast(attrs, [:plan, :seats])
    |> validate_required([:plan, :seats])
    |> validate_inclusion(:plan, Dissonance.Plans.plans())
    |> validate_number(:seats, greater_than_or_equal_to: 0)
  end

  @doc "Assisted moderation's settings: on or off, and up to 200 banned words or phrases."
  def automod_changeset(server, attrs) do
    server
    |> cast(attrs, [:automod_enabled, :automod_words])
    |> update_change(:automod_words, fn words ->
      words
      |> Enum.map(&(&1 |> to_string() |> String.trim() |> String.slice(0, 60)))
      |> Enum.reject(&(&1 == ""))
      |> Enum.uniq_by(&String.downcase/1)
    end)
    |> validate_length(:automod_words, max: 200)
  end
end
