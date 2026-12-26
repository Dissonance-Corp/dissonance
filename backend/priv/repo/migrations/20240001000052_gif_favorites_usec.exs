defmodule Dissonance.Repo.Migrations.GifFavoritesUsec do
  use Ecto.Migration

  # Favorites are listed newest first. To the second, two saved in the same second kept no
  # order (the list came back shuffled, and a test failed now and then).
  def change do
    alter table(:gif_favorites) do
      modify :inserted_at, :utc_datetime_usec, from: :naive_datetime
    end
  end
end
