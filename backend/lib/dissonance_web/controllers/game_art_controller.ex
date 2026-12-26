defmodule DissonanceWeb.GameArtController do
  @moduledoc """
  Pictures of the game someone is playing (see `Dissonance.GameArt`).

  - `PUT /api/me/game-icon` — the desktop app sends `{"game": name, "image": base64 PNG}`
  - `GET /api/users/:user_id/game-icon?game=name` — that person's icon for the game, for
    whoever may see their presence (`Dissonance.PresenceVisibility`): anyone else could ask
    whether a stranger plays a game
  - `GET /api/steam/apps/:app_id/header` — redirects to the game's Steam cover
  """

  use DissonanceWeb, :controller

  alias Dissonance.GameArt

  def put_icon(conn, %{"game" => game, "image" => image}) when is_binary(game) and is_binary(image) do
    with {:ok, binary} <- decode(image),
         :ok <- GameArt.put_icon(conn.assigns.current_user, game, binary) do
      send_resp(conn, :no_content, "")
    else
      {:error, :unavailable} -> conn |> put_status(:service_unavailable) |> json(%{error: "unavailable"})
      {:error, :invalid_game} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_game"})
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_image"})
    end
  end

  def put_icon(conn, _params) do
    conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_image"})
  end

  def icon(conn, %{"user_id" => user_id, "game" => game}) do
    viewer = conn.assigns.current_user

    with true <- Dissonance.PresenceVisibility.visible?(viewer.id, user_id),
         {:ok, image} <- GameArt.get_icon(user_id, game) do
      conn
      |> put_resp_content_type(GameArt.content_type(image), nil)
      # The icon of a game does not change; an hour keeps the voice list from asking again.
      |> put_resp_header("cache-control", "private, max-age=3600")
      |> send_resp(200, image)
    else
      _ -> conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  def icon(conn, _params), do: conn |> put_status(:not_found) |> json(%{error: "not found"})

  def steam_header(conn, %{"app_id" => app_id}) do
    case GameArt.steam_header(app_id) do
      {:ok, url} ->
        conn
        |> put_resp_header("cache-control", "private, max-age=86400")
        |> redirect(external: url)

      {:error, :unavailable} ->
        conn |> put_status(:service_unavailable) |> json(%{error: "unavailable"})

      {:error, :not_found} ->
        conn |> put_status(:not_found) |> json(%{error: "not found"})
    end
  end

  # Accepts plain base64 or a data URL ("data:image/png;base64,...").
  defp decode(image) do
    data =
      case String.split(image, ",", parts: 2) do
        ["data:" <> _, rest] -> rest
        _ -> image
      end

    if byte_size(data) > div(GameArt.max_icon_bytes() * 4, 3) + 4 do
      {:error, :invalid_image}
    else
      case Base.decode64(data, ignore: :whitespace) do
        {:ok, binary} -> {:ok, binary}
        :error -> {:error, :invalid_image}
      end
    end
  end
end
