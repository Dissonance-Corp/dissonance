defmodule Dissonance.E2ee.Attachments do
  @moduledoc """
  The files of an end-to-end encrypted message, as far as the server knows them
  (docs/e2ee.md §7).

  An app encrypts a file before uploading it, so to the server it is opaque bytes: an
  upload of type `application/octet-stream`, stored as `<uuid>.bin` like any other
  (`Dissonance.Storage`). What makes it a file of a message is inside the ciphertext, where
  the server cannot read it. So the app also says, in the clear, which uploads a message
  holds, and the server keeps them on the message as attachments it knows nothing else
  about. That is what lets everything that looks after attachments keep working:

    * `Dissonance.UploadSweeper` keeps a file while a message refers to it;
    * deleting the message drops its files;
    * with `SIGNED_ATTACHMENTS` on, the files become private and each member gets links that
      expire (`Dissonance.PrivateAttachments`, `Dissonance.AttachmentLinks`).

  The server learns how many files a message has and how big they are, which the uploads
  already showed it. Their names, types and content stay in the ciphertext.
  """

  alias Dissonance.{PrivateAttachments, UploadLimits}

  @upload_dir Path.expand("priv/static/uploads")
  # A public upload the server named, stored as opaque bytes.
  @upload ~r|\A/uploads/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\.bin\z|
  @max 10
  @content_type "application/octet-stream"
  # What apps from before encryption show as the file's name.
  @filename "encrypted.bin"

  @doc "The most files one message holds (the same as the envelope's limit)."
  def max, do: @max

  @doc """
  The attachments of a message from the upload paths its app sent: `{:ok, [attachment]}`,
  or `:error` when the list is not one, is too long, repeats a file, or names something
  that is not an opaque upload on this server.
  """
  def from_paths(paths, dir \\ @upload_dir)

  def from_paths(paths, dir) when is_list(paths) and length(paths) <= @max do
    with true <- Enum.all?(paths, &is_binary/1),
         true <- Enum.uniq(paths) == paths,
         files when is_list(files) <- collect(paths, dir) do
      {:ok, files}
    else
      _ -> :error
    end
  end

  def from_paths(_paths, _dir), do: :error

  defp collect(paths, dir) do
    Enum.reduce_while(paths, [], fn path, acc ->
      case file(path, dir) do
        nil -> {:halt, :error}
        attachment -> {:cont, acc ++ [attachment]}
      end
    end)
  end

  defp file(path, dir) do
    with [_, id] <- Regex.run(@upload, path),
         {:ok, %{type: :regular, size: size}} when size > 0 <-
           File.stat(Path.join(dir, id <> ".bin")),
         true <- size <= UploadLimits.file_max_bytes() do
      %{
        "id" => id,
        "url" => path,
        "filename" => @filename,
        "size" => size,
        "contentType" => @content_type,
        "width" => nil,
        "height" => nil
      }
    else
      _ -> nil
    end
  end

  @doc """
  The attachments as they are stored on the message: with `SIGNED_ATTACHMENTS` on, each
  gets its private name, and a private file `sender` cannot read is dropped
  (`Dissonance.PrivateAttachments.claim_attachments/2`). Called when the message is created,
  not before, so a refused message leaves nothing behind.
  """
  def claim(attachments, %Dissonance.Accounts.User{} = sender) when is_list(attachments) do
    PrivateAttachments.claim_attachments(attachments, sender)
  end
end
