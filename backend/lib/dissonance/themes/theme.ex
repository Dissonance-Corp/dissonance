defmodule Dissonance.Themes.Theme do
  @moduledoc "A theme someone made: private to its author until published to the gallery."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "themes" do
    field :name, :string
    field :description, :string
    field :base, :string
    field :data, :map
    field :published_at, :utc_datetime
    field :uses_count, :integer, default: 0

    belongs_to :author, Dissonance.Accounts.User

    timestamps(type: :utc_datetime)
  end

  def changeset(theme, attrs) do
    theme
    |> cast(attrs, [:name, :description, :base, :data])
    |> update_change(:name, &String.trim/1)
    |> update_change(:description, &(&1 && String.trim(&1)))
    |> validate_required([:name, :base, :data])
    |> validate_length(:name, min: 1, max: 40)
    |> validate_length(:description, max: 200)
    |> validate_inclusion(:base, ["dark", "light"])
    |> validate_change(:data, fn :data, data ->
      case Dissonance.Themes.Data.validate(data) do
        :ok -> []
        {:error, why} -> [data: why]
      end
    end)
    |> update_change(:data, &Dissonance.Themes.Data.normalize/1)
  end
end
