defmodule Dissonance.Federation.Outbox.Item do
  @moduledoc "One item waiting to reach another instance (`Dissonance.Federation.Outbox`)."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}

  schema "federation_outbox" do
    field :domain, :string
    field :kind, :string
    field :body, :map, default: %{}
    field :status, :string, default: "pending"
    field :attempts, :integer, default: 0
    field :next_attempt_at, :utc_datetime_usec
    field :last_error, :string

    timestamps(type: :utc_datetime_usec)
  end
end
