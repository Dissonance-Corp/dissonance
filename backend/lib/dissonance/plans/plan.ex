defmodule Dissonance.Plans.Plan do
  @moduledoc "One hosting plan and what it limits (`Dissonance.Plans`)."
  use Ecto.Schema

  @primary_key {:key, :string, autogenerate: false}

  schema "plans" do
    # Limit name => number, or feature name => boolean. A missing key is not limited.
    field :limits, :map, default: %{}

    timestamps()
  end
end
