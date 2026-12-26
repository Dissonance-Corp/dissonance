defmodule DissonanceWeb.GifController do
  @moduledoc "The GIF picker's API. Rules and providers in `Dissonance.Gifs`."
  use DissonanceWeb, :controller

  alias Dissonance.Gifs

  # Only acts on the routes with a :server_id (the server library).
  plug DissonanceWeb.ServerMemberPlug

  # GET /api/gifs/status — which provider searches (nil: search is off), and the person's
  # searches today against their plan's limit (`dailySearches` is null when they have none).
  def status(conn, _params) do
    json(conn, %{
      data: %{
        provider: Gifs.provider() && Atom.to_string(Gifs.provider()),
        maxFavorites: Gifs.max_favorites(),
        dailySearches: Gifs.daily_searches(conn.assigns.current_user.id)
      }
    })
  end

  # GET /api/gifs/trending?next=
  def trending(conn, params), do: browse(conn, nil, params["next"])

  # GET /api/gifs/search?q=&next=
  def search(conn, %{"q" => q} = params) when is_binary(q), do: browse(conn, q, params["next"])

  def search(conn, _params),
    do: conn |> put_status(:unprocessable_entity) |> json(%{error: "q is required"})

  defp browse(conn, query, cursor) do
    case Gifs.browse(conn.assigns.current_user.id, query, cursor) do
      {:ok, %{results: results, next: next}} ->
        json(conn, %{data: results, next: next})

      {:error, :disabled} ->
        conn |> put_status(:not_found) |> json(%{error: "gif_search_disabled"})

      {:error, :rate_limited} ->
        conn |> put_status(:too_many_requests) |> json(%{error: "rate_limited"})

      # The day's searches of their plan are used up (docs/hosting-plans.md).
      {:error, {:plan_limit, key, max}} ->
        DissonanceWeb.PlanLimit.refuse(conn, key, max)

      {:error, _} ->
        conn |> put_status(:bad_gateway) |> json(%{error: "gif_provider_unavailable"})
    end
  end

  # GET /api/me/gifs/favorites
  def favorites(conn, _params) do
    favs =
      conn.assigns.current_user.id
      |> Gifs.list_favorites()
      |> Enum.map(&Gifs.serialize_favorite/1)

    json(conn, %{data: favs, limit: Gifs.max_favorites()})
  end

  # POST /api/me/gifs/favorites  body: {url, preview?, width?, height?, title?}
  def add_favorite(conn, params) do
    attrs = Map.put(params, "preview_url", params["preview"])

    case Gifs.add_favorite(conn.assigns.current_user.id, attrs) do
      {:ok, fav} ->
        conn |> put_status(:created) |> json(%{data: Gifs.serialize_favorite(fav)})

      {:error, :limit} ->
        conn |> put_status(:unprocessable_entity) |> json(%{error: "favorite_limit"})

      {:error, %Ecto.Changeset{errors: errors}} ->
        error =
          if Keyword.has_key?(errors, :url) and match?({"already a favorite", _}, errors[:url]),
            do: "already_favorite",
            else: "invalid_gif"

        conn |> put_status(:unprocessable_entity) |> json(%{error: error})
    end
  end

  # DELETE /api/me/gifs/favorites/:id
  def delete_favorite(conn, %{"id" => id}) do
    case Gifs.delete_favorite(conn.assigns.current_user.id, id) do
      {:ok, _} -> send_resp(conn, :no_content, "")
      _ -> conn |> put_status(:not_found) |> json(%{error: "favorite not found"})
    end
  end

  # GET /api/servers/:server_id/gifs?q=
  def server_library(conn, params) do
    items =
      conn.assigns.server.id
      |> Gifs.server_library(params["q"])
      |> Enum.map(fn g ->
        %{
          url: g.url,
          preview: g.preview,
          width: g.width,
          height: g.height,
          title: g.title,
          author: g.author,
          postedAt: g.posted_at
        }
      end)

    json(conn, %{data: items})
  end
end
