defmodule Dissonance.Gifs.Favorite do
  @moduledoc "A user's starred GIF (see `Dissonance.Gifs`)."
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  schema "gif_favorites" do
    field :url, :string
    field :preview_url, :string
    field :width, :integer
    field :height, :integer
    field :title, :string

    belongs_to :user, Dissonance.Accounts.User

    timestamps(type: :utc_datetime_usec, updated_at: false)
  end

  # An https link (a GIF provider's CDN, a GIF linked in a message) or one of
  # our own uploads. Nothing else: the URL is rendered in messages.
  @url ~r{\A(https://[^\s]+|/uploads/[A-Za-z0-9._-]+)\z}

  def changeset(favorite, attrs) do
    favorite
    |> cast(attrs, [:url, :preview_url, :width, :height, :title])
    |> validate_required([:url])
    |> validate_length(:url, max: 1024)
    |> validate_length(:preview_url, max: 1024)
    |> validate_length(:title, max: 200)
    |> validate_format(:url, @url)
    |> validate_format(:preview_url, @url)
    |> validate_number(:width, greater_than: 0, less_than: 10_000)
    |> validate_number(:height, greater_than: 0, less_than: 10_000)
    |> unique_constraint(:url,
      name: :gif_favorites_user_id_url_index,
      message: "already a favorite"
    )
  end
end
