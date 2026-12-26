defmodule Dissonance.Storage do
  @moduledoc """
  Handles file uploads and storage (Local + S3/LocalStack).
  """

  alias Dissonance.ImageOptimizer
  alias Dissonance.Messaging.Attachment
  alias Dissonance.UploadLimits
  require Logger

  @upload_dir Path.expand("priv/static/uploads")

  # The extension a stored file gets comes from its accepted type, never from the name the
  # client sent: a file called `x.html` declared as anything is never served as a page.
  @extensions %{
    "image/jpeg" => ".jpg",
    "image/png" => ".png",
    "image/gif" => ".gif",
    "image/webp" => ".webp",
    "video/mp4" => ".mp4",
    "video/webm" => ".webm",
    "audio/mpeg" => ".mp3",
    "audio/ogg" => ".ogg",
    "audio/wav" => ".wav",
    "application/pdf" => ".pdf",
    "text/plain" => ".txt",
    "application/zip" => ".zip",
    "application/x-zip-compressed" => ".zip",
    "application/x-tar" => ".tar",
    "application/vnd.rar" => ".rar",
    "application/x-rar-compressed" => ".rar",
    "application/x-rar" => ".rar",
    "application/x-7z-compressed" => ".7z",
    "application/gzip" => ".gz",
    "application/x-gzip" => ".gz",
    "application/octet-stream" => ".bin"
  }

  @doc "The extension a file of `content_type` is stored with (`.bin` for anything unexpected)."
  def extension_for(content_type), do: Map.get(@extensions, content_type, ".bin")

  @doc """
  Uploads a `Plug.Upload` struct and returns metadata map on success.

  The size is measured here, on the file that really arrived (never taken from what the
  client says), against the limit of its kind — see `Dissonance.UploadLimits`. Too big:
  `{:error, {:file_too_large, kind, max_bytes}}`, and nothing is written.
  """
  def upload_file(%Plug.Upload{} = upload) do
    case File.stat(upload.path) do
      {:ok, %{size: size}} ->
        content_type = upload.content_type || MIME.from_path(upload.filename)

        cond do
          content_type not in Attachment.allowed_content_types() ->
            {:error, :invalid_content_type}

          size > UploadLimits.max_bytes_for(content_type) ->
            {:error, {:file_too_large, UploadLimits.kind(content_type), UploadLimits.max_bytes_for(content_type)}}

          true ->
            store(upload, content_type, size)
        end

      _ ->
        {:error, :cannot_read_file}
    end
  end

  # JPEG/PNG/WebP are resized, stripped of metadata and re-encoded as WebP first; only
  # the optimized version is written. Everything else is stored as sent.
  defp store(upload, content_type, size) do
    if ImageOptimizer.optimizable?(content_type) do
      case ImageOptimizer.optimize(upload.path, size) do
        {:ok, opt} ->
          name = Path.rootname(upload.filename) <> ".webp"
          write_binary(opt.binary, name, opt.content_type, opt.width, opt.height)

        {:keep, dims} ->
          write_copy(upload, content_type, size, dims.width, dims.height)

        {:error, :invalid_image} ->
          {:error, :invalid_image}
      end
    else
      write_copy(upload, content_type, size, nil, nil)
    end
  end

  defp write_copy(upload, content_type, size, width, height) do
    {id, safe_name, dest_path} = destination(extension_for(content_type))
    File.cp!(upload.path, dest_path)
    mirror_to_s3("uploads/#{safe_name}", dest_path, content_type)
    {:ok, metadata(id, safe_name, upload.filename, size, content_type, width, height)}
  end

  defp write_binary(binary, filename, content_type, width, height) do
    {id, safe_name, dest_path} = destination(".webp")
    File.write!(dest_path, binary)
    mirror_to_s3("uploads/#{safe_name}", dest_path, content_type)
    {:ok, metadata(id, safe_name, filename, byte_size(binary), content_type, width, height)}
  end

  defp destination(ext) do
    id = Ecto.UUID.generate()
    safe_name = "#{id}#{ext}"
    File.mkdir_p!(@upload_dir)
    {id, safe_name, Path.join(@upload_dir, safe_name)}
  end

  defp metadata(id, safe_name, filename, size, content_type, width, height) do
    %{
      id: id,
      url: "/uploads/#{safe_name}",
      filename: filename,
      size: size,
      content_type: content_type,
      width: width,
      height: height
    }
  end

  @doc """
  Copies a stored file to S3 under `key` when S3 is configured (`s3?/0`). Best
  effort: the local copy is what gets served; a failure only logs.
  """
  def mirror_to_s3(key, path, content_type) do
    s3("copy", key, &ExAws.S3.put_object(&1, key, File.read!(path), content_type: content_type))
  end

  @doc """
  Whether stored files are copied to S3: only with S3 credentials configured
  (`S3_ACCESS_KEY` and `S3_SECRET_KEY`, config/runtime.exs).
  """
  def s3?, do: Application.get_env(:dissonance, :s3_mirror, true)

  @doc """
  Deletes a stored file by its address (`/uploads/<name>`, a server-made name directly in the
  uploads folder) and its S3 copy. Best effort: a file already gone is fine. Anything else
  (another folder, a link elsewhere) is left alone.
  """
  def delete_upload("/uploads/" <> name) do
    if Regex.match?(~r/\A[0-9a-f-]{36}\.[a-z0-9]{1,5}\z/, name) do
      File.rm(Path.join(@upload_dir, name))
      delete_s3_copy("uploads/" <> name)
    end

    :ok
  end

  def delete_upload(_), do: :ok

  @doc "Deletes the S3 copy of `key`, when there are copies. Best effort, like the copy."
  def delete_s3_copy(key), do: s3("delete", key, &ExAws.S3.delete_object(&1, key))

  # `operation` gets the bucket and returns the ExAws operation to run.
  defp s3(action, key, operation) do
    if s3?() do
      bucket = System.get_env("S3_BUCKET", "dissonance")

      case bucket |> operation.() |> ExAws.request() do
        {:ok, _} -> :ok
        {:error, reason} -> warn_s3(action, key, s3_reason(reason))
      end
    end

    :ok
  rescue
    e ->
      warn_s3(action, key, Exception.message(e))
      :ok
  end

  # Only the status: S3's answer to a refused request repeats the access key and the signature.
  defp s3_reason({:http_error, status, _response}), do: "HTTP #{status}"
  defp s3_reason(reason), do: inspect(reason)

  defp warn_s3(action, key, reason),
    do: Logger.warning("[Storage] S3 #{action} of #{key} failed: #{reason}")
end
