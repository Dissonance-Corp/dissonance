defmodule Dissonance.Federation.Peer do
  @moduledoc "Another instance this one knows (`Dissonance.Federation.Peers`)."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  @statuses ~w(allowed seen blocked paused)

  schema "federation_peers" do
    field :domain, :string
    field :status, :string
    field :paused_reason, :string
    field :pinned_fingerprint, :string
    field :keys, {:array, :map}, default: []
    field :card, :map
    field :card_fetched_at, :utc_datetime
    field :last_seen_at, :utc_datetime
    field :last_error, :string
    field :unreachable_since, :utc_datetime
    field :added_by_id, :binary_id

    timestamps(type: :utc_datetime)
  end

  def changeset(peer, attrs) do
    peer
    |> cast(attrs, [
      :domain,
      :status,
      :paused_reason,
      :pinned_fingerprint,
      :keys,
      :card,
      :card_fetched_at,
      :last_error,
      :added_by_id
    ])
    |> validate_required([:domain, :status])
    |> validate_inclusion(:status, @statuses)
    |> unique_constraint(:domain)
  end
end
