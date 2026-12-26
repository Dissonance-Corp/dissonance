defmodule Dissonance.Soundboard.Sound do
  @moduledoc "A short sound of a server's soundboard."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "server_sounds" do
    field :name, :string
    field :emoji, :string
    field :url, :string
    field :volume, :float, default: 1.0

    belongs_to :server, Dissonance.Servers.Server
    belongs_to :uploaded_by, Dissonance.Accounts.User

    timestamps()
  end

  # `cast` turns "" into a nil change on updates; trim only real strings.
  defp trim_name(changeset) do
    update_change(changeset, :name, fn
      name when is_binary(name) -> String.trim(name)
      name -> name
    end)
  end

  @doc "Name, emoji and volume after the fact (the file never changes)."
  def update_changeset(sound, attrs) do
    sound
    |> cast(attrs, [:name, :emoji, :volume])
    |> trim_name()
    |> validate_required([:name])
    |> validate_length(:name, min: 1, max: 32)
    |> validate_length(:emoji, max: 16)
    |> validate_number(:volume, greater_than_or_equal_to: 0.0, less_than_or_equal_to: 1.0)
  end

  @doc "Name, emoji, file and volume. The file must be one of our own uploads."
  def changeset(sound, attrs) do
    sound
    |> cast(attrs, [:name, :emoji, :url, :volume])
    |> trim_name()
    |> validate_required([:name, :url])
    |> validate_length(:name, min: 1, max: 32)
    |> validate_length(:emoji, max: 16)
    |> validate_number(:volume, greater_than_or_equal_to: 0.0, less_than_or_equal_to: 1.0)
    |> validate_format(:url, ~r{^/uploads/[A-Za-z0-9._-]+$})
  end
end
