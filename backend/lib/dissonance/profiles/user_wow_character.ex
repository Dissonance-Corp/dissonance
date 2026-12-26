defmodule Dissonance.Profiles.UserWowCharacter do
  @moduledoc "Um personagem de World of Warcraft que o addon informou para um usuário."

  use Ecto.Schema

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "user_wow_characters" do
    # Nome + reino em minúsculas; identifica o personagem dentro do usuário.
    field :key, :string
    # Já validado por Profiles.sanitize_character/1.
    field :details, :map
    field :last_seen_at, :utc_datetime

    belongs_to :user, Dissonance.Accounts.User

    timestamps()
  end
end
