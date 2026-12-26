defmodule Dissonance.Themes.Use do
  @moduledoc "Someone used a published theme (once each): what the gallery's \"most used\" counts."
  use Ecto.Schema

  @primary_key false
  @foreign_key_type :binary_id

  schema "theme_uses" do
    belongs_to :theme, Dissonance.Themes.Theme
    belongs_to :user, Dissonance.Accounts.User
    timestamps(type: :utc_datetime, updated_at: false)
  end
end
