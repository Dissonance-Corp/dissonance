defmodule DissonanceWeb.ThemeController do
  @moduledoc """
  Themes (`Dissonance.Themes`):

    GET    /api/themes/mine              — my themes
    GET    /api/themes?sort=popular|new&q=&base=dark|light&page=  — the community gallery
    GET    /api/themes/:id               — one (mine, or published)
    POST   /api/themes                   — save a new one (private)
    PATCH  /api/themes/:id               — change mine (`published: true|false` publishes)
    DELETE /api/themes/:id               — delete mine (a platform admin: any published one)
    POST   /api/themes/:id/use           — I use this published theme (counts once)

  A theme's body: `name`, `description`, `base`, `colors`, `radius`, `font`, `style`, `source`, `overrides`.
  """

  use DissonanceWeb, :controller

  alias Dissonance.Themes

  def mine(conn, _params) do
    user = conn.assigns.current_user
    json(conn, %{themes: Enum.map(Themes.list_mine(user), &Themes.serialize(&1, user))})
  end

  def index(conn, params) do
    user = conn.assigns.current_user
    {themes, more?} = Themes.gallery(params)
    json(conn, %{themes: Enum.map(themes, &Themes.serialize(&1, user)), more: more?})
  end

  def show(conn, %{"id" => id}) do
    user = conn.assigns.current_user
    respond(conn, Themes.get(user, id), user)
  end

  def create(conn, params) do
    user = conn.assigns.current_user
    respond(conn, Themes.create(user, attrs(params)), user, 201)
  end

  def update(conn, %{"id" => id} = params) do
    user = conn.assigns.current_user

    result =
      with {:ok, _} <- maybe_update(user, id, params),
           {:ok, theme} <- maybe_publish(user, id, params) do
        {:ok, theme}
      end

    respond(conn, result, user)
  end

  def delete(conn, %{"id" => id}) do
    case Themes.delete(conn.assigns.current_user, id) do
      {:ok, _} -> send_resp(conn, 204, "")
      error -> respond(conn, error, conn.assigns.current_user)
    end
  end

  def use_theme(conn, %{"id" => id}) do
    user = conn.assigns.current_user
    respond(conn, Themes.use_theme(user, id), user)
  end

  # Only what's sent changes; the colors come together with what made them.
  defp maybe_update(user, id, params) do
    attrs = attrs(params)
    if map_size(attrs) == 0, do: Themes.get(user, id), else: Themes.update(user, id, attrs)
  end

  defp maybe_publish(user, id, %{"published" => p}) when is_boolean(p),
    do: Themes.set_published(user, id, p)

  defp maybe_publish(user, id, _), do: Themes.get(user, id)

  defp attrs(params) do
    data =
      params
      |> Map.take(~w(colors radius source overrides font style))
      |> case do
        empty when map_size(empty) == 0 -> nil
        data -> data
      end

    params
    |> Map.take(~w(name description base))
    |> then(fn a -> if data, do: Map.put(a, "data", data), else: a end)
  end

  defp respond(conn, result, user, status \\ 200)

  defp respond(conn, {:ok, theme}, user, status),
    do: conn |> put_status(status) |> json(%{theme: Themes.serialize(theme, user)})

  defp respond(conn, {:error, :not_found}, _, _),
    do: conn |> put_status(404) |> json(%{error: "not_found"})

  defp respond(conn, {:error, :forbidden}, _, _),
    do: conn |> put_status(403) |> json(%{error: "forbidden"})

  defp respond(conn, {:error, :too_many}, _, _),
    do: conn |> put_status(422) |> json(%{error: "too_many_themes"})

  defp respond(conn, {:error, %Ecto.Changeset{} = cs}, _, _) do
    errors = Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)
    conn |> put_status(422) |> json(%{error: "invalid_theme", errors: errors})
  end
end
