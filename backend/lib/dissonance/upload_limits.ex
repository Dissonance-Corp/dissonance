defmodule Dissonance.UploadLimits do
  @moduledoc """
  The one place that says how big an upload may be.

  * Images (`image/*`): `MAX_IMAGE_UPLOAD_BYTES`, default 10 MB. A picture is shrunk and
    re-encoded by `Dissonance.ImageOptimizer` anyway, so a bigger original is never needed.
  * Any other file: `MAX_UPLOAD_BYTES`, default 25 MB.

  The front end keeps the same defaults in `frontend/src/lib/uploadLimits.ts` to refuse a file
  before sending it; this module is what actually decides. Read at run time, so the limits
  can change with the environment, without a rebuild.
  """

  @mb 1_048_576
  @default_image 10 * @mb
  @default_file 25 * @mb
  # Multipart framing and the other fields of the request, on top of the file itself.
  @request_overhead @mb

  @doc "Largest accepted size, in bytes, of an image."
  def image_max_bytes, do: min(env("MAX_IMAGE_UPLOAD_BYTES", @default_image), file_max_bytes())

  @doc "Largest accepted size, in bytes, of any file (an image has its own, smaller, limit)."
  def file_max_bytes, do: env("MAX_UPLOAD_BYTES", @default_file)

  @doc "Which limit applies to a MIME type: `:image` or `:file`."
  def kind(content_type) when is_binary(content_type) do
    if String.starts_with?(content_type, "image/"), do: :image, else: :file
  end

  def kind(_), do: :file

  @doc "The limit, in bytes, for a MIME type."
  def max_bytes_for(content_type) do
    case kind(content_type) do
      :image -> image_max_bytes()
      :file -> file_max_bytes()
    end
  end

  @doc """
  The biggest request body worth reading for an upload: the largest file plus framing.
  Anything above it is refused from its `Content-Length` alone, without receiving it.
  """
  def request_max_bytes, do: file_max_bytes() + @request_overhead

  defp env(name, default) do
    with value when is_binary(value) <- System.get_env(name),
         {n, ""} when n > 0 <- Integer.parse(value) do
      n
    else
      _ -> default
    end
  end
end
