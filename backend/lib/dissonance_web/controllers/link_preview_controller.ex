defmodule DissonanceWeb.LinkPreviewController do
  @moduledoc """
  GET /api/link-previews/image?u=<url>&s=<signature> — a link preview's image, fetched by
  the server (Dissonance.LinkPreviews.image_bytes/1), so readers never reach the linked site.
  Only URLs the server signed when it built a card are served: this is not a general proxy.
  Public like /uploads (the native app's image loader sends no session), but useless without
  a signature.
  """
  use DissonanceWeb, :controller

  alias Dissonance.LinkPreviews

  def image(conn, %{"u" => url, "s" => sig}) do
    with true <- LinkPreviews.valid_signature?(url, sig),
         {:ok, type, bytes} <- LinkPreviews.image_bytes(url) do
      conn
      |> put_resp_content_type(type, nil)
      |> put_resp_header("cache-control", "public, max-age=86400")
      |> put_resp_header("x-content-type-options", "nosniff")
      |> put_resp_header("content-security-policy", "default-src 'none'")
      |> send_resp(200, bytes)
    else
      false -> conn |> put_status(:forbidden) |> json(%{error: "bad signature"})
      _ -> conn |> put_status(:not_found) |> json(%{error: "image not available"})
    end
  end

  def image(conn, _params), do: conn |> put_status(:bad_request) |> json(%{error: "missing parameters"})
end
