defmodule Dissonance.Soundboard.SoundPlay do
  @moduledoc "One play of a soundboard sound, for the \"most played\" and \"recent\" lists."
  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "sound_plays" do
    belongs_to :sound, Dissonance.Soundboard.Sound
    belongs_to :user, Dissonance.Accounts.User

    timestamps(updated_at: false)
  end
end
