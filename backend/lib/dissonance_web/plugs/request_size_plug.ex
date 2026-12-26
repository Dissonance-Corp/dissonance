defmodule DissonanceWeb.RequestSizePlug do
  @moduledoc """
  Turns away a request whose body is bigger than its route may receive, before the body is
  read. `Plug.Parsers` would otherwise receive the whole thing (writing multipart files to
  disk) before any route, or even the sign-in check, runs: anyone could send hundreds of
  megabytes to any address.

    * `POST /api/desktop/releases` (installers, ~120 MB): `MAX_REQUEST_BYTES`, default 300 MB.
    * Everything else: the largest upload plus framing (`UploadLimits.request_max_bytes/0`).
      JSON and form bodies have their own, much smaller, cap in `Plug.Parsers` (endpoint.ex).

  A body sent without a `Content-Length` (chunked) is refused with 411, except on the
  releases route: browsers, the desktop apps and `curl -F` always send the length, and
  without it the size is only known after reading it.
  """

  import Plug.Conn

  alias Dissonance.UploadLimits

  @release_path "/api/desktop/releases"

  def init(opts), do: opts

  def call(conn, _opts) do
    max = max_bytes(conn)

    case get_req_header(conn, "content-length") do
      [length] ->
        case Integer.parse(length) do
          {n, ""} when n > max -> too_large(conn)
          _ -> conn
        end

      _ ->
        if chunked?(conn) and conn.request_path != @release_path, do: length_required(conn), else: conn
    end
  end

  @doc "Largest body accepted for the releases route (`MAX_REQUEST_BYTES`, default 300 MB)."
  def release_max_bytes do
    case Integer.parse(System.get_env("MAX_REQUEST_BYTES") || "") do
      {n, ""} when n > 0 -> n
      _ -> 314_572_800
    end
  end

  defp max_bytes(%Plug.Conn{method: "POST", request_path: @release_path}), do: release_max_bytes()
  defp max_bytes(_conn), do: UploadLimits.request_max_bytes()

  defp chunked?(conn) do
    conn |> get_req_header("transfer-encoding") |> Enum.any?(&(&1 |> String.downcase() |> String.contains?("chunked")))
  end

  # The upload route answers with the limit the client shows the user.
  defp too_large(%Plug.Conn{request_path: "/api/upload"} = conn) do
    reply(conn, 413, %{error: "File exceeds maximum upload size", maxBytes: UploadLimits.file_max_bytes(), kind: "file"})
  end

  defp too_large(conn), do: reply(conn, 413, %{error: "request_too_large"})

  defp length_required(conn), do: reply(conn, 411, %{error: "length_required"})

  defp reply(conn, status, body) do
    Dissonance.Security.record(:refused, DissonanceWeb.ClientIP.get(conn))

    conn
    |> put_resp_content_type("application/json")
    |> send_resp(status, Jason.encode!(body))
    |> halt()
  end
end
