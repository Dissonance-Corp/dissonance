defmodule Dissonance.Rail.Layout do
  @moduledoc "A person's server rail: see `Dissonance.Rail`."

  use Ecto.Schema

  @primary_key {:user_id, :binary_id, autogenerate: false}

  schema "rail_layouts" do
    field :items, {:array, :map}, default: []

    timestamps(inserted_at: false, type: :utc_datetime)
  end
end
