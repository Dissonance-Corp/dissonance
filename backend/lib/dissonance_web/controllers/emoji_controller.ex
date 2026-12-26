defmodule DissonanceWeb.EmojiController do
  @moduledoc "Custom server emoji: list, add, rename, delete; rules in `Dissonance.Emojis`."
  use DissonanceWeb, :controller

  alias Dissonance.Emojis

  plug DissonanceWeb.ServerMemberPlug when action in [:index, :create, :update, :delete]

  # GET /api/servers/:server_id/emojis
  def index(conn, _params) do
    emojis = conn.assigns.server.id |> Emojis.list_server_emojis() |> Enum.map(&Emojis.serialize/1)
    json(conn, %{data: emojis, limit: Emojis.max_emojis(conn.assigns.server)})
  end

  # GET /api/me/emojis: every emoji the user can use (all their servers).
  def usable(conn, _params) do
    emojis =
      conn.assigns.current_user.id
      |> Emojis.list_usable()
      |> Enum.map(fn {e, server_name} -> Emojis.serialize(e, server_name) end)

    json(conn, %{data: emojis})
  end

  # POST /api/servers/:server_id/emojis  body: {name, url} (url from POST /api/upload)
  def create(conn, params) do
    case Emojis.create_emoji(conn.assigns.server.id, conn.assigns.membership, params) do
      {:ok, emoji} -> conn |> put_status(:created) |> json(%{data: Emojis.serialize(emoji)})
      {:error, :forbidden} -> forbidden(conn)
      {:error, :limit} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "emoji_limit"})
      {:error, %Ecto.Changeset{} = cs} -> invalid(conn, cs)
    end
  end

  # PATCH /api/servers/:server_id/emojis/:id  body: {name}
  def update(conn, %{"id" => id} = params) do
    with %{} = emoji <- Emojis.get_server_emoji(conn.assigns.server.id, id),
         {:ok, emoji} <- Emojis.rename_emoji(emoji, conn.assigns.membership, params) do
      json(conn, %{data: Emojis.serialize(emoji)})
    else
      nil -> not_found(conn)
      {:error, :forbidden} -> forbidden(conn)
      {:error, %Ecto.Changeset{} = cs} -> invalid(conn, cs)
    end
  end

  # DELETE /api/servers/:server_id/emojis/:id
  def delete(conn, %{"id" => id}) do
    with %{} = emoji <- Emojis.get_server_emoji(conn.assigns.server.id, id),
         {:ok, _} <- Emojis.delete_emoji(emoji, conn.assigns.membership) do
      send_resp(conn, :no_content, "")
    else
      nil -> not_found(conn)
      {:error, :forbidden} -> forbidden(conn)
      {:error, _} -> conn |> put_status(:unprocessable_entity) |> json(%{error: "could not delete emoji"})
    end
  end

  # GET /api/emojis/:id (no auth): the image, for `<:name:id>` in any message. Like
  # Discord's, custom emoji images are public; the redirect lets clients that
  # only know the id show it.
  def image(conn, %{"id" => id}) do
    case Emojis.get_emoji(id) do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "emoji not found"})

      emoji ->
        conn
        |> put_resp_header("cache-control", "public, max-age=86400")
        |> redirect(to: emoji.url)
    end
  end

  defp forbidden(conn), do: conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})
  defp not_found(conn), do: conn |> put_status(:not_found) |> json(%{error: "emoji not found"})

  # "name_taken" for a duplicate name, "invalid_emoji" otherwise.
  defp invalid(conn, %Ecto.Changeset{errors: errors}) do
    taken = Enum.any?(errors, fn {field, {msg, _}} -> field == :name and msg == "already taken" end)
    conn |> put_status(:unprocessable_entity) |> json(%{error: if(taken, do: "name_taken", else: "invalid_emoji")})
  end
end
