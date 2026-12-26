defmodule Dissonance.FocusMode.ServerNotificationSetting do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @levels ~w(all mentions none)

  schema "server_notification_settings" do
    # Silenced since; nil is not silenced. `muted_until` nil: until turned back on.
    field :muted_at, :utc_datetime
    field :muted_until, :utc_datetime
    # What its channels without a level of their own notify of.
    field :level, :string, default: "all"
    # @everyone and @here are plain messages.
    field :suppress_everyone, :boolean, default: false
    # No notice of calendar events that invite the whole server.
    field :mute_events, :boolean, default: false
    # Pushes on the phone while the app is closed.
    field :mobile_push, :boolean, default: true

    belongs_to :user, Dissonance.Accounts.User
    belongs_to :server, Dissonance.Servers.Server

    timestamps()
  end

  @doc "The choices (not the silence, which has its own functions)."
  def changeset(setting, attrs) do
    setting
    |> cast(attrs, [:level, :suppress_everyone, :mute_events, :mobile_push])
    |> validate_required([:level, :suppress_everyone, :mute_events, :mobile_push])
    |> validate_inclusion(:level, @levels)
    |> unique_constraint([:user_id, :server_id])
  end
end
