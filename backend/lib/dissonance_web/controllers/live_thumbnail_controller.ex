defmodule DissonanceWeb.LiveThumbnailController do
  @moduledoc """
  The still picture of a live (see `Dissonance.LiveThumbnails`).

  - `PUT    /api/channels/:channel_id/live/thumbnail` — whoever is live sends `{"image": base64}`
  - `DELETE /api/channels/:channel_id/live/thumbnail` — the live ended
  - `GET    /api/channels/:channel_id/live/:user_id/thumbnail` — the picture itself
  """

  use DissonanceWeb, :controller

  alias Dissonance.LiveThumbnails

  def update(conn, %{"channel_id" => channel_id, "image" => image}) when is_binary(image) do
    with {:ok, binary} <- decode(image),
         :ok <- LiveThumbnails.put(channel_id, conn.assigns.current_user, binary) do
      send_resp(conn, :no_content, "")
    else
      {:error, :not_found} -> conn |> put_status(:not_found) |> json(%{error: "channel not found"})
      {:error, :permission_denied} -> conn |> put_status(:forbidden) |> json(%{error: "permission_denied"})
      {:error, :unavailable} -> conn |> put_status(:service_unavailable) |> json(%{error: "unavailable"})
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_image"})
    end
  end

  def update(conn, _params) do
    conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_image"})
  end

  def delete(conn, %{"channel_id" => channel_id}) do
    :ok = LiveThumbnails.delete(channel_id, conn.assigns.current_user)
    send_resp(conn, :no_content, "")
  end

  def show(conn, %{"channel_id" => channel_id, "user_id" => user_id}) do
    case LiveThumbnails.get(channel_id, conn.assigns.current_user, user_id) do
      {:ok, image} ->
        conn
        |> put_resp_content_type(LiveThumbnails.content_type(image), nil)
        # A new picture arrives every ~30s; the app asks again with a different query string.
        |> put_resp_header("cache-control", "private, max-age=20")
        |> send_resp(200, image)

      {:error, :not_found} ->
        conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  # Accepts plain base64 or a data URL ("data:image/jpeg;base64,...").
  defp decode(image) do
    data =
      case String.split(image, ",", parts: 2) do
        ["data:" <> _, rest] -> rest
        _ -> image
      end

    if byte_size(data) > div(LiveThumbnails.max_bytes() * 4, 3) + 4 do
      {:error, :invalid_image}
    else
      case Base.decode64(data, ignore: :whitespace) do
        {:ok, binary} -> {:ok, binary}
        :error -> {:error, :invalid_image}
      end
    end
  end
end
