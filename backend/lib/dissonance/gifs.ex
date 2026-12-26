defmodule Dissonance.Gifs do
  @moduledoc """
  GIFs for the picker: search and trending through a GIF provider, the user's
  synced favorites, and the server's own library (GIFs already posted there).

  Providers (Tenor's API shut down in June 2026): KLIPY or GIPHY, whichever
  the server admin configured — `GIF_PROVIDER` (`klipy` | `giphy`), else the
  first with a key in `KLIPY_API_KEY` / `GIPHY_API_KEY`. Without a key,
  search is off and the picker still has favorites and the server library.
  Keys never reach the clients: every request goes through here, cached in
  Redis so a small free quota stretches (and per-user rate limited).

  Where hosting is charged, a person whose servers are all on a plan that limits GIF
  searches has that many a day (`Dissonance.Plans.gif_searches_per_day/1`). Only a search
  that reaches the provider counts: an answer from the cache, the trending list,
  favorites and the server's library are free.

  Every provider result is normalized to
  `%{id, title, url, preview, width, height}`: `url` is what gets sent in a
  message, `preview` a light animated rendition for the grid.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Gifs.Favorite
  alias Dissonance.Messaging.{Attachment, Message}
  alias Dissonance.Channels.Channel

  @max_favorites 500
  @page_size 30
  @cache_ttl 600
  @user_limit_per_minute 90

  def max_favorites, do: @max_favorites

  # -- provider ----------------------------------------------------------------

  @doc "The configured provider, `:klipy`, `:giphy` or `nil` (search off)."
  def provider do
    klipy = env("KLIPY_API_KEY")
    giphy = env("GIPHY_API_KEY")

    case env("GIF_PROVIDER") do
      "klipy" when klipy != nil ->
        :klipy

      "giphy" when giphy != nil ->
        :giphy

      _ ->
        cond do
          klipy -> :klipy
          giphy -> :giphy
          true -> nil
        end
    end
  end

  defp env(name) do
    case System.get_env(name) do
      nil -> nil
      v -> if String.trim(v) == "", do: nil, else: String.trim(v)
    end
  end

  @doc """
  Trending GIFs (`query` nil) or a search, one page. `cursor` is the `next`
  of the previous page. `{:ok, %{results, next}}`, or `{:error, reason}` with
  reason `:disabled`, `:rate_limited`, `:provider`, or
  `{:plan_limit, :gif_searches_per_day, max}` when the person has used the day's searches.
  """
  def browse(user_id, query, cursor \\ nil) do
    query = query && String.trim(query)
    query = if query in [nil, ""], do: nil, else: String.slice(query, 0, 100)

    with p when is_atom(p) and p != nil <- provider() || {:error, :disabled},
         :ok <- rate_limit(user_id) do
      key = Enum.join(["gifs", p, query || "~trending", cursor || "0"], ":")

      case cache_get(key) do
        {:ok, page} ->
          {:ok, page}

        :miss ->
          # Only a search has a daily limit, and only for some people.
          max = query && Dissonance.Plans.gif_searches_per_day(user_id)

          with :ok <- daily_room(user_id, max),
               {:ok, page} <- fetch(p, user_id, query, cursor) do
            cache_put(key, page)
            if max, do: count_search(user_id)
            {:ok, page}
          end
      end
    else
      {:error, _} = e -> e
    end
  end

  @doc """
  The person's searches today against their plan's limit, `%{max: 20, used: 3}`, or nil
  when they have no limit.
  """
  def daily_searches(user_id) do
    case Dissonance.Plans.gif_searches_per_day(user_id) do
      nil -> nil
      max -> %{max: max, used: searches_today(user_id)}
    end
  end

  defp daily_room(_user_id, nil), do: :ok

  defp daily_room(user_id, max) do
    if searches_today(user_id) >= max,
      do: {:error, {:plan_limit, :gif_searches_per_day, max}},
      else: :ok
  end

  # The day is UTC's. Without Redis nothing is counted, like the rate limit below.
  defp daily_key(user_id), do: "gifs:day:#{user_id}:#{Date.to_iso8601(Date.utc_today(), :basic)}"

  defp searches_today(user_id) do
    with {:ok, count} when is_binary(count) <- Redix.command(:redix, ["GET", daily_key(user_id)]),
         {n, ""} <- Integer.parse(count) do
      n
    else
      _ -> 0
    end
  end

  defp count_search(user_id) do
    key = daily_key(user_id)
    Redix.pipeline(:redix, [["INCR", key], ["EXPIRE", key, "172800"]])
  end

  defp rate_limit(user_id) do
    key = "gifs:rl:#{user_id}:#{div(System.system_time(:second), 60)}"

    case Redix.pipeline(:redix, [["INCR", key], ["EXPIRE", key, "70"]]) do
      {:ok, [n, _]} when n > @user_limit_per_minute -> {:error, :rate_limited}
      _ -> :ok
    end
  end

  defp cache_get(key) do
    with {:ok, json} when is_binary(json) <- Redix.command(:redix, ["GET", key]),
         {:ok, %{"results" => results} = page} <- Jason.decode(json) do
      {:ok, %{results: Enum.map(results, &atomize/1), next: page["next"]}}
    else
      _ -> :miss
    end
  end

  defp cache_put(key, page) do
    Redix.command(:redix, ["SET", key, Jason.encode!(page), "EX", Integer.to_string(@cache_ttl)])
  end

  defp atomize(m) do
    %{
      id: m["id"],
      title: m["title"],
      url: m["url"],
      preview: m["preview"],
      width: m["width"],
      height: m["height"]
    }
  end

  defp http(url, params) do
    opts =
      Keyword.merge(
        [params: params, receive_timeout: 6_000, retry: false],
        Application.get_env(:dissonance, :gifs_http, [])
      )

    case Req.get(url, opts) do
      {:ok, %{status: 200, body: body}} when is_map(body) -> {:ok, body}
      {:ok, %{status: status}} -> {:error, {:status, status}}
      {:error, e} -> {:error, e}
    end
  end

  defp fetch(:klipy, user_id, query, cursor) do
    key = env("KLIPY_API_KEY")
    base = env("KLIPY_API_URL") || "https://api.klipy.com"
    page = parse_int(cursor, 1)
    path = if query, do: "search", else: "trending"

    params =
      [
        page: page,
        per_page: @page_size,
        customer_id: customer_id(user_id),
        content_filter: "medium"
      ] ++
        if(query, do: [q: query], else: [])

    case http("#{base}/api/v1/#{key}/gifs/#{path}", params) do
      {:ok, %{"data" => %{"data" => items} = data}} ->
        results =
          items
          |> Enum.filter(&(&1["type"] in [nil, "gif"]))
          |> Enum.map(&klipy_item/1)
          |> Enum.reject(&is_nil/1)

        {:ok, %{results: results, next: if(data["has_next"], do: Integer.to_string(page + 1))}}

      other ->
        log_provider_error(:klipy, other)
        {:error, :provider}
    end
  end

  defp fetch(:giphy, _user_id, query, cursor) do
    key = env("GIPHY_API_KEY")
    offset = parse_int(cursor, 0)
    path = if query, do: "search", else: "trending"

    params =
      [api_key: key, limit: @page_size, offset: offset, rating: "pg-13"] ++
        if(query, do: [q: query], else: [])

    case http("https://api.giphy.com/v1/gifs/#{path}", params) do
      {:ok, %{"data" => items} = body} when is_list(items) ->
        results = items |> Enum.map(&giphy_item/1) |> Enum.reject(&is_nil/1)
        total = get_in(body, ["pagination", "total_count"]) || 0
        next = offset + length(items)

        {:ok,
         %{results: results, next: if(items != [] and next < total, do: Integer.to_string(next))}}

      other ->
        log_provider_error(:giphy, other)
        {:error, :provider}
    end
  end

  defp log_provider_error(provider, result) do
    require Logger
    Logger.warning("GIF provider #{provider} failed: #{inspect(result, limit: 5)}")
  end

  @doc false
  def klipy_item(%{"file" => file} = item) when is_map(file) do
    big = file["md"] || file["hd"] || %{}
    small = file["sm"] || file["xs"] || big

    with %{"url" => url} = gif <- big["gif"] do
      %{
        id: "klipy:#{item["id"]}",
        title: item["title"] || "",
        url: url,
        preview: get_in(small, ["webp", "url"]) || get_in(small, ["gif", "url"]) || url,
        width: gif["width"],
        height: gif["height"]
      }
    else
      _ -> nil
    end
  end

  def klipy_item(_), do: nil

  @doc false
  def giphy_item(%{"images" => images} = item) when is_map(images) do
    original = images["original"] || %{}
    small = images["fixed_width"] || original

    case original["url"] do
      url when is_binary(url) ->
        %{
          id: "giphy:#{item["id"]}",
          title: item["title"] || "",
          url: strip_query(url),
          preview: small["webp"] || small["url"] || url,
          width: parse_int(original["width"], nil),
          height: parse_int(original["height"], nil)
        }

      _ ->
        nil
    end
  end

  def giphy_item(_), do: nil

  # GIPHY adds tracking parameters to media URLs; the file works without.
  defp strip_query(url), do: url |> String.split("?", parts: 2) |> hd()

  # KLIPY asks for a stable per-user id; never the real one.
  defp customer_id(user_id),
    do:
      :crypto.hash(:sha256, "dissonance-gifs:" <> to_string(user_id))
      |> Base.encode16(case: :lower)
      |> binary_part(0, 32)

  defp parse_int(nil, default), do: default
  defp parse_int(n, _default) when is_integer(n), do: n

  defp parse_int(s, default) when is_binary(s) do
    case Integer.parse(s) do
      {n, ""} when n >= 0 -> n
      _ -> default
    end
  end

  defp parse_int(_, default), do: default

  # -- favorites ---------------------------------------------------------------

  def list_favorites(user_id) do
    Repo.all(from f in Favorite, where: f.user_id == ^user_id, order_by: [desc: f.inserted_at])
  end

  def add_favorite(user_id, attrs) do
    count = Repo.aggregate(from(f in Favorite, where: f.user_id == ^user_id), :count)

    if count >= @max_favorites do
      {:error, :limit}
    else
      # A GIF from the server's library comes with a signed link to a private attachment,
      # which expires: the favorite keeps a public copy instead (Dissonance.PrivateAttachments).
      attrs =
        Enum.reduce(["url", "preview_url", :url, :preview_url], attrs, fn key, acc ->
          if is_map_key(acc, key), do: Map.update!(acc, key, &Dissonance.PrivateAttachments.publicize/1), else: acc
        end)

      %Favorite{user_id: user_id} |> Favorite.changeset(attrs) |> Repo.insert()
    end
  end

  def delete_favorite(user_id, id) do
    with {:ok, uuid} <- Ecto.UUID.cast(id),
         %Favorite{} = f <- Repo.get_by(Favorite, id: uuid, user_id: user_id) do
      Repo.delete(f)
    else
      _ -> {:error, :not_found}
    end
  end

  def serialize_favorite(%Favorite{} = f) do
    %{
      id: f.id,
      url: f.url,
      preview: f.preview_url || f.url,
      width: f.width,
      height: f.height,
      title: f.title || ""
    }
  end

  # -- the server's own library ------------------------------------------------

  # A GIF linked in a message: a .gif URL, or a provider's media link.
  @gif_in_text ~r{https?://[^\s<>]+?\.gif(?:\?[^\s<>]*)?(?=[\s<>]|$)|https://(?:media\d*\.giphy\.com|static\.klipy\.com)/[^\s<>]+}i

  @doc """
  GIFs already posted in the server's channels, newest first and one per
  URL: linked in the text or attached as image/gif. `query` filters by the
  message text (the GIF's context — the server's inside jokes).
  """
  def server_library(server_id, query \\ nil, limit \\ 60) do
    like = query && String.trim(query) != "" && "%" <> escape_like(String.trim(query)) <> "%"

    linked =
      from m in Message,
        join: c in Channel,
        on: c.id == m.channel_id,
        join: u in assoc(m, :author),
        where: c.server_id == ^server_id and not m.deleted,
        where:
          fragment(
            "? ~* ?",
            m.content,
            "\\.gif(\\?|\\s|$)|giphy\\.com/media|static\\.klipy\\.com"
          ),
        order_by: [desc: m.inserted_at],
        limit: 400,
        select: {m.content, m.inserted_at, u.display_name}

    linked = if like, do: where(linked, [m], ilike(m.content, ^like)), else: linked

    attached =
      from a in Attachment,
        join: m in Message,
        on: m.id == a.message_id,
        join: c in Channel,
        on: c.id == m.channel_id,
        join: u in assoc(m, :author),
        where: c.server_id == ^server_id and not m.deleted and a.content_type == "image/gif",
        order_by: [desc: m.inserted_at],
        limit: 200,
        select: {a.url, a.width, a.height, a.filename, m.content, m.inserted_at, u.display_name}

    attached =
      if like,
        do: where(attached, [a, m], ilike(m.content, ^like) or ilike(a.filename, ^like)),
        else: attached

    from_text =
      linked
      |> Repo.all()
      |> Enum.flat_map(fn {content, at, author} ->
        context =
          content |> String.replace(@gif_in_text, "") |> String.trim() |> String.slice(0, 120)

        @gif_in_text
        |> Regex.scan(content || "")
        |> Enum.map(fn [url] ->
          %{
            url: url,
            preview: url,
            width: nil,
            height: nil,
            title: context,
            author: author,
            posted_at: at
          }
        end)
      end)

    from_files =
      attached
      |> Repo.all()
      |> Enum.map(fn {url, w, h, filename, content, at, author} ->
        title = (content || "") |> String.trim() |> String.slice(0, 120)

        # A posted GIF is a message attachment: a private one goes out signed.
        url = Dissonance.AttachmentLinks.sign(url)

        %{
          url: url,
          preview: url,
          width: w,
          height: h,
          title: if(title == "", do: filename, else: title),
          author: author,
          posted_at: at
        }
      end)

    (from_text ++ from_files)
    |> Enum.sort_by(& &1.posted_at, {:desc, NaiveDateTime})
    |> Enum.uniq_by(& &1.url)
    |> Enum.take(limit)
  end

  defp escape_like(s), do: String.replace(s, ~r/[\\%_]/, "\\\\\\0")
end
