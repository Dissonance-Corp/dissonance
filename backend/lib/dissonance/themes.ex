defmodule Dissonance.Themes do
  @moduledoc """
  Themes people make (Settings → Appearance) and the community gallery.

  A theme belongs to its author's account, so it is on every device they sign in on. It stays
  private until published: then everyone sees it in the gallery, with its author and how many
  people use it, and can use it too. Using one (`use_theme/2`) counts once per person; the
  gallery sorts by that ("most used") or by when it was published.

  Only the author edits, publishes or deletes a theme; a platform admin can also delete a
  published one (moderation). What a theme carries is checked by `Dissonance.Themes.Data`.
  """

  import Ecto.Query, warn: false

  alias Dissonance.{ChatAccess, Repo}
  alias Dissonance.Accounts.User
  alias Dissonance.Themes.{Theme, Use}

  @max_per_user 50
  @page_size 24

  # ---------------------------------------------------------------------------
  # Mine
  # ---------------------------------------------------------------------------

  @doc "My themes (private and published), the last changed first."
  def list_mine(%User{id: user_id}) do
    from(t in Theme,
      where: t.author_id == ^user_id,
      order_by: [desc: t.updated_at, desc: t.id],
      preload: :author
    )
    |> Repo.all()
  end

  @doc "Saves a new theme (private). `attrs`: name, description, base, data."
  def create(%User{id: user_id}, attrs) do
    if Repo.aggregate(from(t in Theme, where: t.author_id == ^user_id), :count) >= @max_per_user do
      {:error, :too_many}
    else
      %Theme{author_id: user_id}
      |> Theme.changeset(Map.take(attrs, ~w(name description base data)))
      |> Repo.insert()
      |> preload()
    end
  end

  @doc "Changes one of my themes (a published one changes in the gallery too)."
  def update(%User{} = user, id, attrs) do
    with {:ok, theme} <- mine(user, id) do
      # Only what's sent changes: a new radius keeps the colors.
      attrs = Map.update(attrs, "data", nil, fn data -> data && Map.merge(theme.data, data) end)

      theme
      |> Theme.changeset(
        Map.take(attrs, ~w(name description base data))
        |> Map.reject(fn {_, v} -> is_nil(v) end)
      )
      |> Repo.update()
      |> preload()
    end
  end

  @doc "Into the gallery (`true`) or back to private (`false`)."
  def set_published(%User{} = user, id, published?) do
    with {:ok, theme} <- mine(user, id) do
      at =
        if published?, do: theme.published_at || DateTime.utc_now() |> DateTime.truncate(:second)

      theme |> Ecto.Changeset.change(published_at: at) |> Repo.update() |> preload()
    end
  end

  @doc "Deletes a theme: mine, or (a platform admin) any published one."
  def delete(%User{} = user, id) do
    with true <- ChatAccess.valid_uuid?(id),
         %Theme{} = theme <- Repo.get(Theme, id),
         true <- theme.author_id == user.id or (theme.published_at != nil and admin?(user)) do
      Repo.delete(theme)
    else
      false -> {:error, :forbidden}
      _ -> {:error, :not_found}
    end
  end

  defp admin?(%User{id: id}), do: Dissonance.Servers.platform_admin?(id)

  defp mine(%User{id: user_id}, id) do
    with true <- ChatAccess.valid_uuid?(id),
         %Theme{author_id: ^user_id} = theme <- Repo.get(Theme, id) do
      {:ok, theme}
    else
      %Theme{} -> {:error, :forbidden}
      _ -> {:error, :not_found}
    end
  end

  defp preload({:ok, theme}), do: {:ok, Repo.preload(theme, :author, force: true)}
  defp preload(error), do: error

  # ---------------------------------------------------------------------------
  # The gallery
  # ---------------------------------------------------------------------------

  @doc """
  Published themes. `opts`: `sort` ("popular" | "new"), `q` (in the name or the author's),
  `base` ("dark" | "light"), `page` (from 1). Returns `{themes, more?}`.
  """
  def gallery(opts \\ %{}) do
    page = max(to_int(opts["page"], 1), 1)

    query =
      from(t in Theme,
        join: a in assoc(t, :author),
        where: not is_nil(t.published_at),
        preload: [author: a]
      )
      |> filter_base(opts["base"])
      |> search(opts["q"])
      |> sort(opts["sort"])
      |> limit(^(@page_size + 1))
      |> offset(^((page - 1) * @page_size))

    rows = Repo.all(query)
    {Enum.take(rows, @page_size), length(rows) > @page_size}
  end

  defp filter_base(q, base) when base in ["dark", "light"], do: where(q, [t], t.base == ^base)
  defp filter_base(q, _), do: q

  defp search(q, text) when is_binary(text) do
    case String.trim(text) do
      "" ->
        q

      text ->
        like = "%" <> String.replace(text, ~r/[\\%_]/, "\\\\\\0") <> "%"
        where(q, [t, a], ilike(t.name, ^like) or ilike(a.display_name, ^like))
    end
  end

  defp search(q, _), do: q

  defp sort(q, "new"), do: order_by(q, [t], desc: t.published_at, desc: t.id)
  defp sort(q, _), do: order_by(q, [t], desc: t.uses_count, desc: t.published_at, desc: t.id)

  defp to_int(v, _default) when is_integer(v), do: v

  defp to_int(v, default) when is_binary(v) do
    case Integer.parse(v) do
      {n, ""} -> n
      _ -> default
    end
  end

  defp to_int(_, default), do: default

  @doc "A theme I can see: mine, or a published one."
  def get(%User{id: user_id}, id) do
    with true <- ChatAccess.valid_uuid?(id),
         %Theme{} = theme <- Repo.get(Theme, id),
         true <- theme.author_id == user_id or theme.published_at != nil do
      {:ok, Repo.preload(theme, :author)}
    else
      _ -> {:error, :not_found}
    end
  end

  @doc """
  I started using a published theme: it counts once per person (not for its author), however
  many times or devices.
  """
  def use_theme(%User{} = user, id) do
    with {:ok, theme} <- get(user, id),
         false <- is_nil(theme.published_at) do
      if theme.author_id != user.id do
        {n, _} =
          Repo.insert_all(
            Use,
            [
              %{
                theme_id: theme.id,
                user_id: user.id,
                inserted_at: DateTime.utc_now() |> DateTime.truncate(:second)
              }
            ],
            on_conflict: :nothing
          )

        if n == 1,
          do: Repo.update_all(from(t in Theme, where: t.id == ^theme.id), inc: [uses_count: 1])
      end

      get(user, id)
    else
      true -> {:error, :not_found}
      error -> error
    end
  end

  @doc "The payload the apps get."
  def serialize(%Theme{} = t, %User{id: viewer}) do
    %{
      id: t.id,
      name: t.name,
      description: t.description,
      base: t.base,
      colors: t.data["colors"] || %{},
      radius: t.data["radius"] || 8,
      font: t.data["font"] || "inter",
      style: t.data["style"] || "default",
      source: t.data["source"],
      overrides: t.data["overrides"] || [],
      published: not is_nil(t.published_at),
      publishedAt: t.published_at,
      uses: t.uses_count,
      mine: t.author_id == viewer,
      author:
        t.author &&
          %{id: t.author.id, name: t.author.display_name, avatarUrl: t.author.avatar_url},
      updatedAt: t.updated_at
    }
  end
end
