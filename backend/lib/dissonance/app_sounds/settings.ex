defmodule Dissonance.AppSounds.Settings do
  @moduledoc "A person's app sound settings: see `Dissonance.AppSounds`."

  use Ecto.Schema

  @primary_key {:user_id, :binary_id, autogenerate: false}

  schema "sound_settings" do
    field :settings, :map, default: %{}

    timestamps(inserted_at: false, type: :utc_datetime)
  end
end
