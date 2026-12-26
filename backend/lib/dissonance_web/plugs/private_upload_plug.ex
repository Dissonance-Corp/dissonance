defmodule DissonanceWeb.PrivateUploadPlug do
  @moduledoc """
  Guards the private attachment folder (`/uploads/a/`, see `Dissonance.AttachmentLinks`):
  a request goes on to `Plug.Static` only with a valid, unexpired signed link. Anything else
  there gets 403 `{"error": "link_expired"}`, the answer the apps take as "ask for a fresh
  link" (`POST /api/attachments/links`). The rest of `/uploads` is not touched.

  A served file may be cached only by the viewer's own browser or app, and only until its
  link expires.

  The folder is recognised the way `Plug.Static` will open it, not as the request spells it:
  `Plug.Static` percent-decodes each part of the path before it looks for the file, so
  `/uploads/%61/<file>` is the same file as `/uploads/a/<file>`. Any spelling of the folder
  comes through here, and only the plain one (`/uploads/a/<file>`, what a signature is made
  over) can carry a valid link: the others are always refused.
  """
  import Plug.Conn

  alias Dissonance.AttachmentLinks

  def init(opts), do: opts

  def call(%Plug.Conn{path_info: ["uploads", folder | _]} = conn, _opts) do
    if private_folder?(folder), do: guard(conn), else: conn
  end

  def call(conn, _opts), do: conn

  # Decoded as `Plug.Static` decodes it. Letter case and trailing dots or spaces are ignored
  # too: some file systems open `A` or `a.` as `a` (on the others there is no such folder,
  # and refusing costs nothing). A part that cannot be decoded is not this folder, and
  # `Plug.Static` refuses it by itself.
  defp private_folder?(segment) do
    decoded =
      try do
        URI.decode(segment)
      rescue
        ArgumentError -> segment
      end

    Regex.replace(~r/[. ]+\z/, String.downcase(decoded), "") == "a"
  end

  defp guard(conn) do
    params = URI.decode_query(conn.query_string)
    now = System.os_time(:second)

    if AttachmentLinks.private?(conn.request_path) and
         AttachmentLinks.valid?(conn.request_path, params["e"], params["s"], now) do
      {expires, ""} = Integer.parse(params["e"])

      register_before_send(conn, fn conn ->
        put_resp_header(conn, "cache-control", "private, max-age=#{AttachmentLinks.max_age(expires, now)}")
      end)
    else
      conn
      |> put_resp_content_type("application/json")
      |> put_resp_header("cache-control", "no-store")
      |> send_resp(403, ~s({"error":"link_expired"}))
      |> halt()
    end
  end
end
