defmodule Dissonance.Release do
  @moduledoc """
  Tasks for the production release, where `mix` isn't available
  (`bin/dissonance eval "Dissonance.Release.migrate()"`, run by rel/start.sh before the server).
  """

  @app :dissonance

  @doc "Runs every pending migration (what `mix ecto.migrate` does in development)."
  def migrate do
    load_app()

    for repo <- Application.fetch_env!(@app, :ecto_repos) do
      {:ok, _, _} = Ecto.Migrator.with_repo(repo, &Ecto.Migrator.run(&1, :up, all: true))
    end
  end

  defp load_app do
    Application.ensure_all_started(:ssl)
    Application.load(@app)
  end
end
