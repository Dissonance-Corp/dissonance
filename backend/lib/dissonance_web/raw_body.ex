defmodule DissonanceWeb.RawBody do
  @moduledoc """
  `Plug.Parsers` body reader that keeps the untouched request body in
  `conn.assigns.raw_body`, but ONLY for the webhooks (e-mail provider, LiveKit, payment provider) and the requests of
  other instances (`/api/federation/…`): their signature is computed over the exact bytes, which a
  parsed-and-re-encoded JSON would not match. Every other request (uploads included) is read as
  usual and nothing is kept.
  """

  @webhook_paths ["/api/webhooks/resend", "/api/webhooks/livekit", "/api/webhooks/abacatepay"]

  def read_body(conn, opts) do
    case Plug.Conn.read_body(conn, opts) do
      {:ok, body, conn} ->
        if keep?(conn.request_path),
          do: {:ok, body, Plug.Conn.assign(conn, :raw_body, (conn.assigns[:raw_body] || "") <> body)},
          else: {:ok, body, conn}

      # A body read in pieces: keep each piece (federation bodies are at most 1 MB).
      {:more, body, conn} ->
        if keep?(conn.request_path),
          do: {:more, body, Plug.Conn.assign(conn, :raw_body, (conn.assigns[:raw_body] || "") <> body)},
          else: {:more, body, conn}

      other ->
        other
    end
  end

  defp keep?(path), do: path in @webhook_paths or String.starts_with?(path, "/api/federation/")
end
