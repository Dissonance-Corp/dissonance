defmodule DissonanceWeb.SoundController do
  @moduledoc "Server soundboard: list, add, delete and play sounds. Rules in `Dissonance.Soundboard`."
  use DissonanceWeb, :controller

  alias Dissonance.Soundboard

  plug DissonanceWeb.ServerMemberPlug

  # GET /api/servers/:server_id/sounds
  def index(conn, _params) do
    sounds =
      conn.assigns.server.id
      |> Soundboard.list_sounds(conn.assigns.current_user.id)
      |> Enum.map(fn {sound, plays, my_plays, my_last} -> serialize(sound, plays, my_plays, my_last) end)

    json(conn, %{data: sounds, limit: Soundboard.max_sounds(conn.assigns.server)})
  end

  # POST /api/servers/:server_id/sounds  body: {name, emoji, url, volume}
  def create(conn, params) do
    case Soundboard.create_sound(conn.assigns.server.id, conn.assigns.membership, params) do
      {:ok, sound} ->
        conn |> put_status(:created) |> json(%{data: serialize(sound, 0, 0, nil)})

      {:error, :forbidden} ->
        conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

      {:error, :limit} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "sound_limit"})

      {:error, %Ecto.Changeset{}} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_sound"})
    end
  end

  # PATCH /api/servers/:server_id/sounds/:id  body: {name?, emoji?, volume?}
  def update(conn, %{"id" => id} = params) do
    with %{} = sound <- Soundboard.get_sound(conn.assigns.server.id, id),
         {:ok, sound} <- Soundboard.update_sound(sound, conn.assigns.membership, params) do
      {plays, my_plays, my_last} = Soundboard.play_stats(sound, conn.assigns.current_user.id)
      json(conn, %{data: serialize(sound, plays, my_plays, my_last)})
    else
      nil -> conn |> put_status(:not_found) |> json(%{error: "sound not found"})
      {:error, :forbidden} -> conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})
      {:error, %Ecto.Changeset{}} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "invalid_sound"})
    end
  end

  # DELETE /api/servers/:server_id/sounds/:id
  def delete(conn, %{"id" => id}) do
    with %{} = sound <- Soundboard.get_sound(conn.assigns.server.id, id),
         {:ok, _} <- Soundboard.delete_sound(sound, conn.assigns.membership) do
      send_resp(conn, :no_content, "")
    else
      nil -> conn |> put_status(:not_found) |> json(%{error: "sound not found"})
      {:error, :forbidden} -> conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "could not delete sound"})
    end
  end

  # POST /api/servers/:server_id/sounds/:id/play
  # The client broadcasts the sound to the call only after this succeeds.
  def play(conn, %{"id" => id}) do
    with %{} = sound <- Soundboard.get_sound(conn.assigns.server.id, id),
         {:ok, _} <- Soundboard.record_play(sound, conn.assigns.membership) do
      send_resp(conn, :no_content, "")
    else
      nil -> conn |> put_status(:not_found) |> json(%{error: "sound not found"})
      {:error, :forbidden} -> conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "could not play sound"})
    end
  end

  defp serialize(sound, plays, my_plays, my_last) do
    %{
      id: sound.id,
      name: sound.name,
      emoji: sound.emoji,
      url: sound.url,
      volume: sound.volume,
      uploadedById: sound.uploaded_by_id,
      plays: plays,
      myPlays: my_plays,
      myLastPlayedAt: my_last,
      createdAt: sound.inserted_at
    }
  end
end
