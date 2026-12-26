defmodule DissonanceWeb.StickerController do
  @moduledoc "Server stickers: list, add, edit, delete; rules in `Dissonance.Stickers`."
  use DissonanceWeb, :controller

  alias Dissonance.Stickers

  plug DissonanceWeb.ServerMemberPlug when action in [:index, :create, :update, :delete]

  # GET /api/servers/:server_id/stickers
  def index(conn, _params) do
    stickers =
      conn.assigns.server.id |> Stickers.list_server_stickers() |> Enum.map(&Stickers.serialize/1)

    json(conn, %{data: stickers, limit: Stickers.max_stickers(conn.assigns.server)})
  end

  # GET /api/me/stickers: every sticker the user can send (all their servers).
  def usable(conn, _params) do
    stickers =
      conn.assigns.current_user.id
      |> Stickers.list_usable()
      |> Enum.map(fn {s, server_name} -> Stickers.serialize(s, server_name) end)

    json(conn, %{data: stickers})
  end

  # POST /api/servers/:server_id/stickers  body: {name, url, description?, emoji?}
  def create(conn, params) do
    case Stickers.create_sticker(conn.assigns.server.id, conn.assigns.membership, params) do
      {:ok, sticker} ->
        conn |> put_status(:created) |> json(%{data: Stickers.serialize(sticker)})

      {:error, :forbidden} ->
        forbidden(conn)

      {:error, :limit} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "sticker_limit"})

      {:error, %Ecto.Changeset{} = cs} ->
        invalid(conn, cs)
    end
  end

  # PATCH /api/servers/:server_id/stickers/:id  body: {name?, description?, emoji?}
  def update(conn, %{"id" => id} = params) do
    with %{} = sticker <- Stickers.get_server_sticker(conn.assigns.server.id, id),
         {:ok, sticker} <- Stickers.update_sticker(sticker, conn.assigns.membership, params) do
      json(conn, %{data: Stickers.serialize(sticker)})
    else
      nil -> not_found(conn)
      {:error, :forbidden} -> forbidden(conn)
      {:error, %Ecto.Changeset{} = cs} -> invalid(conn, cs)
    end
  end

  # DELETE /api/servers/:server_id/stickers/:id
  def delete(conn, %{"id" => id}) do
    with %{} = sticker <- Stickers.get_server_sticker(conn.assigns.server.id, id),
         {:ok, _} <- Stickers.delete_sticker(sticker, conn.assigns.membership) do
      send_resp(conn, :no_content, "")
    else
      nil ->
        not_found(conn)

      {:error, :forbidden} ->
        forbidden(conn)

      {:error, _} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "could not delete sticker"})
    end
  end

  # GET /api/stickers/:id (no auth): the image, for `<sticker:id>` in any message.
  def image(conn, %{"id" => id}) do
    case Stickers.get_sticker(id) do
      nil ->
        conn |> put_status(:not_found) |> json(%{error: "sticker not found"})

      sticker ->
        conn
        |> put_resp_header("cache-control", "public, max-age=86400")
        |> redirect(to: sticker.url)
    end
  end

  # GET /api/stickers/:id/info (no auth): name and description, for a sticker
  # in a message whose server the viewer is not in.
  def info(conn, %{"id" => id}) do
    case Stickers.get_sticker(id) do
      nil ->
        not_found(conn)

      s ->
        json(conn, %{
          data: %{id: s.id, name: s.name, description: s.description, animated: s.animated}
        })
    end
  end

  defp forbidden(conn),
    do: conn |> put_status(:forbidden) |> json(%{error: "insufficient permissions"})

  defp not_found(conn), do: conn |> put_status(:not_found) |> json(%{error: "sticker not found"})

  defp invalid(conn, %Ecto.Changeset{errors: errors}) do
    taken =
      Enum.any?(errors, fn {field, {msg, _}} -> field == :name and msg == "already taken" end)

    conn
    |> put_status(:unprocessable_entity)
    |> json(%{error: if(taken, do: "name_taken", else: "invalid_sticker")})
  end
end
