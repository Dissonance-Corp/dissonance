defmodule Dissonance.Repo.Migrations.AddBannerColorsToServers do
  use Ecto.Migration

  def change do
    # The server's cover: a two-colour gradient ("#RRGGBB" each). nil = the default cover.
    alter table(:servers) do
      add :banner_from, :string
      add :banner_to, :string
    end
  end
end
