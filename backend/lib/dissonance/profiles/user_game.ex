defmodule Dissonance.Profiles.UserGame do
  @moduledoc "Accumulated play time of one game for one user."

  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "user_games" do
    field :name, :string
    field :total_seconds, :integer, default: 0
    field :last_seen_at, :utc_datetime
    # Detalhes do último jogo visto (ex.: o personagem de WoW), já validados por Profiles.
    field :details, :map

    belongs_to :user, Dissonance.Accounts.User

    timestamps()
  end

  def changeset(game, attrs) do
    game
    |> cast(attrs, [:user_id, :name, :total_seconds, :last_seen_at])
    |> update_change(:name, &normalize_name/1)
    |> validate_required([:user_id, :name, :last_seen_at])
    |> validate_length(:name, min: 1, max: 80)
    |> validate_number(:total_seconds, greater_than_or_equal_to: 0)
    |> unique_constraint([:user_id, :name])
  end

  @doc "Collapses whitespace and strips control characters from a reported game name."
  def normalize_name(name) when is_binary(name) do
    name
    |> String.replace(~r/[\p{C}]/u, " ")
    |> String.replace(~r/\s+/u, " ")
    |> String.trim()
  end

  def normalize_name(_), do: ""
end
