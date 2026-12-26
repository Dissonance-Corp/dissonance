defmodule DissonanceWeb.UploadHeaders do
  @moduledoc """
  Headers for everything served from `/uploads` (see `DissonanceWeb.Endpoint`).

  Uploads live on the app's own origin, so a file a user sent must never run as a page there:
  an HTML or SVG file opened directly would otherwise run its scripts with the viewer's session.

    * `X-Content-Type-Options: nosniff`: the browser keeps the type the extension gives and never
      guesses a page out of a file's bytes.
    * `Content-Security-Policy` with `sandbox` and nothing allowed but images and media: even a
      page (an old upload, before extensions came from the server) opens without scripts, forms
      or same-origin access.
    * `Content-Disposition: attachment` for anything that is not an image, video or audio: it
      downloads instead of opening in the tab.
  """

  @csp "default-src 'none'; img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'; sandbox"

  # What the chat shows inline (`<img>`, `<video>`, `<audio>`); everything else downloads.
  @inline ~w(.jpg .jpeg .png .gif .webp .mp4 .webm .mp3 .ogg .wav)

  @doc "Called by `Plug.Static` with the request (`headers: {__MODULE__, :headers, []}`)."
  def headers(conn) do
    base = [{"x-content-type-options", "nosniff"}, {"content-security-policy", @csp}]

    if inline?(conn.request_path) do
      base
    else
      [{"content-disposition", "attachment"} | base]
    end
  end

  @doc "Whether a stored file at `path` is shown in the page rather than downloaded."
  def inline?(path) when is_binary(path), do: String.downcase(Path.extname(path)) in @inline
end
