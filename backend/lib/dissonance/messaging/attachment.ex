defmodule Dissonance.Messaging.Attachment do
  use Ecto.Schema
  import Ecto.Changeset

  @primary_key {:id, :binary_id, autogenerate: true}
  @foreign_key_type :binary_id

  # MIME types allowed for upload. Not SVG: it is a document that can carry scripts, and the
  # app's images are all raster.
  @allowed_content_types ~w(
    image/jpeg image/png image/gif image/webp
    video/mp4 video/webm
    audio/mpeg audio/ogg audio/wav
    application/pdf
    text/plain
    application/zip application/x-zip-compressed application/x-tar
    application/vnd.rar application/x-rar-compressed application/x-rar
    application/x-7z-compressed application/gzip application/x-gzip
    application/octet-stream
  )

  def allowed_content_types, do: @allowed_content_types

  schema "message_attachments" do
    field :url, :string
    field :filename, :string
    field :size, :integer
    field :content_type, :string
    field :width, :integer
    field :height, :integer
    # A clip of a live: deleted (file and row) once this passes, see Dissonance.ClipExpiry.
    field :expires_at, :utc_datetime

    belongs_to :message, Dissonance.Messaging.Message

    timestamps(updated_at: false)
  end

  @required ~w(url filename size content_type message_id)a
  @optional ~w(id width height expires_at)a

  @doc "How long a clip stays: the app asks with `\"expires\": \"1d\"`, the server sets the time."
  def clip_lifetime_seconds, do: 86_400

  # A public upload as `POST /api/upload` names it: its id and its extension.
  @upload ~r|\A/uploads/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\.[a-z0-9]{1,5}\z|

  @doc """
  An attachment as a client sent it (atom or string keys), with its `id` only when that is
  the id of the upload its `url` points to (`/uploads/<id>.<ext>`, what the upload route
  answered). Any other id is dropped, and the attachment gets a new one.

  `Dissonance.ClipExpiry` deletes the upload `<id>.<ext>` along with a clip: with an id the
  client could choose freely, it would name someone else's file. Called on the attachment
  as it arrived, before `Dissonance.PrivateAttachments` gives it its private name.
  """
  def own_id(%{} = attrs) do
    url = Map.get(attrs, "url") || Map.get(attrs, :url)

    upload =
      case is_binary(url) && Regex.run(@upload, url) do
        [_, id] -> id
        _ -> nil
      end

    Enum.reduce([:id, "id"], attrs, fn key, acc ->
      if is_map_key(acc, key) and (is_nil(upload) or Map.get(acc, key) != upload),
        do: Map.delete(acc, key),
        else: acc
    end)
  end

  def own_id(other), do: other

  def changeset(attachment, attrs) do
    attrs = attrs |> normalize_attrs() |> clip_expiry()

    changeset =
      attachment
      |> cast(attrs, @required ++ @optional)
      |> validate_required(@required)
      |> validate_length(:filename, min: 1, max: 255)
      |> validate_inclusion(:content_type, @allowed_content_types)
      # A file this server stored, never an outside address (a tracking image) or a
      # `javascript:` link.
      # (`/uploads/a/…`: the private copy made when the message was sent.)
      |> validate_format(:url, ~r{\A/uploads/(a/)?[A-Za-z0-9._-]+\z})

    # The size the message carries is checked again here (the upload route already did, but a
    # client could send any attachment map): against the limit of this kind of file.
    changeset
    |> validate_number(:size,
      greater_than: 0,
      less_than_or_equal_to: Dissonance.UploadLimits.max_bytes_for(get_field(changeset, :content_type))
    )
    |> assoc_constraint(:message)
  end

  defp normalize_attrs(attrs) when is_map(attrs) do
    attrs
    |> Enum.map(fn
      {"contentType", v} -> {"content_type", v}
      {:contentType, v} -> {"content_type", v}
      {k, v} -> {to_string(k), v}
    end)
    |> Map.new()
  end

  defp normalize_attrs(attrs), do: attrs

  # Only the one lifetime there is; any other value (or an `expires_at` sent by the client) is
  # ignored, so no attachment is kept longer, or shorter, than the rule.
  defp clip_expiry(attrs) when is_map(attrs) do
    attrs = Map.delete(attrs, "expires_at")

    case attrs["expires"] do
      "1d" ->
        at = DateTime.utc_now() |> DateTime.add(clip_lifetime_seconds(), :second) |> DateTime.truncate(:second)
        Map.put(attrs, "expires_at", at)

      _ ->
        attrs
    end
  end

  defp clip_expiry(attrs), do: attrs
end
