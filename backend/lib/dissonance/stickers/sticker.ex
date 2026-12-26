defmodule Dissonance.Stickers.Sticker do
  @moduledoc "A server's sticker (see `Dissonance.Stickers`)."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "server_stickers" do
    field :name, :string
    field :description, :string
    field :emoji, :string
    field :url, :string
    field :animated, :boolean, default: false

    belongs_to :server, Dissonance.Servers.Server
    belongs_to :uploaded_by, Dissonance.Accounts.User

    timestamps()
  end

  @doc """
  Name (2 to 30 characters, free text, unique in the server), an optional
  description (up to 100) and related emoji, and the image: one of our own
  uploads, PNG/APNG, GIF or WebP; a GIF is animated.
  """
  def changeset(sticker, attrs) do
    sticker
    |> cast(attrs, [:name, :description, :emoji, :url])
    |> trims()
    |> validate_required([:name, :url])
    |> validate_texts()
    |> validate_format(:url, ~r{^/uploads/[A-Za-z0-9._-]+\.(png|gif|webp)$}i)
    |> put_animated()
    |> unique_constraint(:name,
      name: :server_stickers_server_id_name_index,
      message: "already taken"
    )
  end

  @doc "Name, description and emoji can change; the image can't."
  def update_changeset(sticker, attrs) do
    sticker
    |> cast(attrs, [:name, :description, :emoji])
    |> trims()
    |> validate_required([:name])
    |> validate_texts()
    |> unique_constraint(:name,
      name: :server_stickers_server_id_name_index,
      message: "already taken"
    )
  end

  defp trims(changeset) do
    Enum.reduce([:name, :description, :emoji], changeset, fn field, cs ->
      update_change(cs, field, fn
        v when is_binary(v) -> String.trim(v)
        v -> v
      end)
    end)
  end

  defp validate_texts(changeset) do
    changeset
    |> validate_length(:name, min: 2, max: 30)
    |> validate_length(:description, max: 100)
    |> validate_length(:emoji, max: 16)
  end

  defp put_animated(changeset) do
    case get_change(changeset, :url) do
      nil -> changeset
      url -> put_change(changeset, :animated, String.ends_with?(String.downcase(url), ".gif"))
    end
  end
end
