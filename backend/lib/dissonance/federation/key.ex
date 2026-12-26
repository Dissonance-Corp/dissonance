defmodule Dissonance.Federation.Key do
  @moduledoc "One of this instance's signing keys (`Dissonance.Federation.Keys`)."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}

  schema "federation_keys" do
    field :key_id, :string
    field :public_key, :binary
    field :private_key, :binary, redact: true
    field :signed_by, :string
    field :signature, :binary
    field :retired_at, :utc_datetime

    timestamps(type: :utc_datetime)
  end
end
