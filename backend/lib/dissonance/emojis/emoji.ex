defmodule Dissonance.Emojis.Emoji do
  @moduledoc "A server's custom emoji."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "server_emojis" do
    field :name, :string
    field :url, :string
    field :animated, :boolean, default: false

    belongs_to :server, Dissonance.Servers.Server
    belongs_to :uploaded_by, Dissonance.Accounts.User

    timestamps()
  end

  @doc """
  Name and image. The name is what goes between colons (`:party_parrot:`):
  2 to 32 letters, digits or underscores, unique in the server. The image must
  be one of our own uploads, PNG, GIF, WebP or JPEG; a GIF is animated.
  """
  def changeset(emoji, attrs) do
    emoji
    |> cast(attrs, [:name, :url])
    |> update_change(:name, &String.trim/1)
    |> validate_required([:name, :url])
    |> validate_name()
    |> validate_format(:url, ~r{^/uploads/[A-Za-z0-9._-]+\.(png|gif|webp|jpe?g)$}i)
    |> put_animated()
    |> unique_constraint(:name, name: :server_emojis_server_id_name_index, message: "already taken")
  end

  @doc "Renaming keeps the image."
  def rename_changeset(emoji, attrs) do
    emoji
    |> cast(attrs, [:name])
    |> update_change(:name, &String.trim/1)
    |> validate_required([:name])
    |> validate_name()
    |> unique_constraint(:name, name: :server_emojis_server_id_name_index, message: "already taken")
  end

  defp validate_name(changeset) do
    changeset
    |> validate_length(:name, min: 2, max: 32)
    |> validate_format(:name, ~r/^[A-Za-z0-9_]+$/)
  end

  defp put_animated(changeset) do
    case get_change(changeset, :url) do
      nil -> changeset
      url -> put_change(changeset, :animated, String.ends_with?(String.downcase(url), ".gif"))
    end
  end
end
