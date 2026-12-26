defmodule Dissonance.ImageOptimizer do
  @moduledoc """
  Server-side image pass run on every upload (the web client already shrinks
  pictures before sending, but other clients don't): checks the file really
  decodes, scales the longest side down to 2048px, strips metadata (EXIF/GPS)
  and re-encodes as WebP.

  Only JPEG, PNG and WebP are touched. GIF (may be animated) and SVG (vector)
  go through as they are, and so does an animated WebP.

  The original is kept when the WebP would not save enough, but only when it carries no
  metadata (EXIF, XMP, IPTC): a phone photo's location used to stay in it that way.
  """

  alias Vix.Vips.Image, as: Vimage

  @max_side 2048
  @quality 82
  # Without a resize, the WebP must be at most this fraction of the original to win.
  @min_gain 0.9
  # Refuses decompression bombs: a small file that decodes to a huge bitmap.
  @max_pixels 100_000_000

  @optimizable ~w(image/jpeg image/png image/webp)
  # The header fields libvips reads metadata into (a photo's camera, time and place).
  @metadata ~w(exif-data xmp-data iptc-data)

  @type result ::
          {:ok, %{binary: binary(), content_type: String.t(), width: pos_integer(), height: pos_integer()}}
          | {:keep, %{width: pos_integer() | nil, height: pos_integer() | nil}}
          | {:error, :invalid_image}

  def optimizable?(content_type), do: content_type in @optimizable

  @doc """
  Optimizes the image at `path` (`original_size` bytes).

    * `{:ok, optimized}` - store `optimized.binary` instead of the original.
    * `{:keep, dimensions}` - store the original: re-encoding would not help, and it
      carries no metadata (an animated image is always kept).
    * `{:error, :invalid_image}` - the file is not a decodable image.
  """
  @spec optimize(Path.t(), non_neg_integer()) :: result()
  def optimize(path, original_size) do
    with {:ok, image} <- Image.open(path),
         :ok <- check_pixels(image) do
      if Image.pages(image) > 1 do
        {:keep, %{width: Image.width(image), height: Image.height(image)}}
      else
        reencode(path, image, original_size)
      end
    else
      _ -> {:error, :invalid_image}
    end
  end

  defp reencode(path, %Vimage{} = image, original_size) do
    with {:ok, thumb} <- Image.thumbnail(path, @max_side, resize: :down),
         dims = %{width: Image.width(thumb), height: Image.height(thumb)},
         {:ok, binary} <-
           Image.write(thumb, :memory, suffix: ".webp", quality: @quality, strip_metadata: true) do
      resized? = Image.width(image) != dims.width or Image.height(image) != dims.height

      if worth_keeping?(original_size, byte_size(binary), resized?) or metadata?(image) do
        {:ok, Map.merge(dims, %{binary: binary, content_type: "image/webp"})}
      else
        {:keep, dims}
      end
    else
      _ -> {:error, :invalid_image}
    end
  end

  # Unreadable header: counted as carrying some, so the stripped copy is stored.
  defp metadata?(%Vimage{} = image) do
    case Vimage.header_field_names(image) do
      {:ok, names} -> Enum.any?(names, &(&1 in @metadata))
      _ -> true
    end
  end

  defp check_pixels(image) do
    if Image.width(image) * Image.height(image) <= @max_pixels, do: :ok, else: :too_big
  end

  @doc false
  def worth_keeping?(_original, optimized, _resized?) when optimized <= 0, do: false
  def worth_keeping?(original, optimized, true), do: optimized < original
  def worth_keeping?(original, optimized, false), do: optimized <= original * @min_gain
end
