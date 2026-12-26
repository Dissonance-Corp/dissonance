defmodule Dissonance.AttachmentLinks do
  @moduledoc """
  Signed, expiring links for message attachments.

  Attachment files live in `/uploads/a/` (moved there when their message is sent). That folder
  is only served with a valid link (`DissonanceWeb.PrivateUploadPlug`):

      /uploads/a/<file>?e=<expiry, unix seconds>&s=<signature>

  The database keeps the plain path; `sign/1` is applied whenever a message goes out (REST,
  websocket, GIF library, admin reports). Anything else (`/uploads/<file>`: avatars, emoji,
  stickers, sounds, icons; outside addresses) is returned unchanged, so callers can pass any
  URL through it.

  The expiry is the end of the next UTC day: a link lives 24 to 48 hours and stays the same
  all day, so browser and app caches keep working. Signature: HMAC-SHA256 with
  `SECRET_KEY_BASE` over the path and the expiry, cut to 128 bits (like `LinkPreviews.sign/1`).

  Someone who got a link keeps it until it expires, kicked from the server or not: images are
  fetched without a session (the native app's loader sends none), so a link can't be checked
  against a person.
  """

  @prefix "/uploads/a/"
  @day 86_400
  @file_name ~r/\A[A-Za-z0-9][A-Za-z0-9._-]*\z/

  @doc "The folder of private attachment files, as a URL path prefix."
  def prefix, do: @prefix

  @doc "Whether `url` is a private attachment path (`/uploads/a/<file>`), signed or not."
  def private?(url) when is_binary(url) do
    case path_of(url) do
      @prefix <> name -> Regex.match?(@file_name, name)
      _ -> false
    end
  end

  def private?(_), do: false

  @doc "The path of `url` without its query string or fragment."
  def path_of(url) when is_binary(url), do: url |> String.split(["?", "#"], parts: 2) |> hd()

  @doc """
  The signed link for a private attachment path; any other URL comes back unchanged. A link
  that is already signed is signed again (its old query is dropped).
  """
  def sign(url, now \\ System.os_time(:second))

  def sign(url, now) when is_binary(url) do
    if private?(url) do
      path = path_of(url)
      expires = expiry(now)
      path <> "?" <> URI.encode_query(%{"e" => expires, "s" => signature(path, expires)})
    else
      url
    end
  end

  def sign(other, _now), do: other

  @doc "Whether `signature` is valid for `path` and `expires` (unix seconds) is still ahead."
  def valid?(path, expires, signature, now \\ System.os_time(:second))

  def valid?(path, expires, signature, now) when is_binary(path) and is_binary(signature) do
    case Integer.parse(to_string(expires)) do
      {e, ""} when e > now and e <= now + 3 * @day ->
        Plug.Crypto.secure_compare(signature(path, e), signature)

      _ ->
        false
    end
  end

  def valid?(_, _, _, _), do: false

  @doc "Seconds a link made now stays valid (for `Cache-Control`)."
  def max_age(expires, now \\ System.os_time(:second)), do: max(expires - now, 0)

  # End of the next UTC day.
  defp expiry(now), do: (div(now, @day) + 2) * @day

  defp signature(path, expires) do
    secret = Application.get_env(:dissonance, DissonanceWeb.Endpoint)[:secret_key_base] || ""

    :crypto.mac(:hmac, :sha256, secret, "attachment:" <> path <> "|" <> Integer.to_string(expires))
    |> binary_part(0, 16)
    |> Base.url_encode64(padding: false)
  end
end
