defmodule Dissonance.AppSounds.Sound do
  @moduledoc "One of a person's own sound files, usable for any app sound (see `Dissonance.AppSounds`)."

  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "user_sounds" do
    field :name, :string
    field :url, :string
    field :size, :integer
    field :content_type, :string

    belongs_to :user, Dissonance.Accounts.User

    timestamps(type: :utc_datetime)
  end

  @doc "A new sound: its name, and the stored file (made by `Dissonance.AppSounds`, never sent by a client)."
  def changeset(sound, attrs) do
    sound
    |> cast(attrs, [:name, :url, :size, :content_type])
    |> trim_name()
    |> validate_required([:name, :url, :size, :content_type])
    |> validate_length(:name, min: 1, max: 32)
    |> validate_format(:url, ~r{\A/uploads/[A-Za-z0-9._-]+\z})
  end

  @doc "Only the name changes after the fact."
  def rename_changeset(sound, attrs) do
    sound
    |> cast(attrs, [:name])
    |> trim_name()
    |> validate_required([:name])
    |> validate_length(:name, min: 1, max: 32)
  end

  # `cast` turns "" into a nil change; trim only real strings.
  defp trim_name(changeset) do
    update_change(changeset, :name, fn
      name when is_binary(name) -> String.trim(name)
      name -> name
    end)
  end
end
