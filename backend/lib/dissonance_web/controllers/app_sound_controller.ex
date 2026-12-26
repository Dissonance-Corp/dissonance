defmodule DissonanceWeb.AppSoundController do
  @moduledoc """
  The person's app sounds, the same on every device (`Dissonance.AppSounds`).

    GET    /api/me/sounds          — `{settings, sounds, limits}`
    PUT    /api/me/sounds/settings — `{settings}` replaces them; answers like GET
    POST   /api/me/sounds          — multipart `file` + `name`: adds a sound of theirs;
                                     `{sound, settings, sounds, limits}`
    PATCH  /api/me/sounds/:id      — `{name}` renames it; answers like GET
    DELETE /api/me/sounds/:id      — deletes it (and clears it from every event); answers like GET
  """

  use DissonanceWeb, :controller

  alias Dissonance.AppSounds

  plug DissonanceWeb.Throttle, :upload when action in [:create]

  def show(conn, _params) do
    json(conn, AppSounds.get(conn.assigns.current_user))
  end

  def update_settings(conn, %{"settings" => settings}) do
    case AppSounds.put_settings(conn.assigns.current_user, settings) do
      {:ok, view} -> json(conn, view)
      {:error, :invalid} -> error(conn, 422, "invalid_settings")
    end
  end

  def update_settings(conn, _params), do: error(conn, 422, "invalid_settings")

  def create(conn, %{"file" => %Plug.Upload{} = upload} = params) do
    case AppSounds.add_sound(conn.assigns.current_user, upload, params["name"]) do
      {:ok, sound, view} ->
        conn
        |> put_status(:created)
        |> json(Map.put(view, :sound, AppSounds.serialize_sound(sound)))

      {:error, :limit} ->
        error(conn, 422, "sound_limit")

      {:error, :too_large} ->
        conn
        |> put_status(413)
        |> json(%{error: "sound_too_large", maxBytes: AppSounds.max_bytes()})

      {:error, :not_audio} ->
        error(conn, 422, "not_audio")

      {:error, :invalid_name} ->
        error(conn, 422, "invalid_name")

      {:error, _} ->
        error(conn, 500, "upload_failed")
    end
  end

  def create(conn, _params), do: error(conn, 400, "missing_file")

  def update(conn, %{"id" => id} = params) do
    case AppSounds.rename_sound(conn.assigns.current_user, id, params["name"]) do
      {:ok, view} -> json(conn, view)
      {:error, :not_found} -> error(conn, 404, "sound_not_found")
      {:error, :invalid_name} -> error(conn, 422, "invalid_name")
    end
  end

  def delete(conn, %{"id" => id}) do
    case AppSounds.delete_sound(conn.assigns.current_user, id) do
      {:ok, view} -> json(conn, view)
      {:error, :not_found} -> error(conn, 404, "sound_not_found")
    end
  end

  defp error(conn, status, code), do: conn |> put_status(status) |> json(%{error: code})
end
