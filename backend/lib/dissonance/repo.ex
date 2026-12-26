defmodule Dissonance.Repo do
  use Ecto.Repo,
    otp_app: :dissonance,
    adapter: Ecto.Adapters.Postgres
end
