defmodule Dissonance.GameArt do
  @moduledoc """
  Pictures for the game someone is playing, shown next to their name in a voice channel.

  - **Icon**: the desktop app sends the icon of the game's executable (a small PNG), once per
    game. It is kept in Redis for a while, one per person and game, so it only ever shows for
    the person who sent it (nobody can change the icon others see for a game).
  - **Steam cover**: for a game installed through Steam the app sends its Steam app id. The
    cover's address comes from the Steam store (new games have a hash in it), and is cached.

  Both are best effort: without Redis or Steam, the game shows its initial as before.
  """

  alias Dissonance.Accounts.User
  alias Dissonance.Profiles.UserGame

  @icon_ttl_seconds 30 * 24 * 3600
  @max_icon_bytes 64_000
  @steam_ttl_seconds 7 * 24 * 3600
  # A game Steam does not know (or has no cover): asked again a day later.
  @steam_missing_ttl_seconds 24 * 3600
  @max_steam_app_id 100_000_000

  @doc "The largest icon accepted, in bytes."
  def max_icon_bytes, do: @max_icon_bytes

  # ---------------------------------------------------------------------------
  # Icon
  # ---------------------------------------------------------------------------

  @doc """
  Stores `image` (PNG, JPEG or WebP) as the icon of `game` for `user`.
  Returns `:ok` or `{:error, :invalid_game | :invalid_image | :unavailable}`.
  """
  def put_icon(%User{id: user_id}, game, image) when is_binary(game) and is_binary(image) do
    with {:ok, key} <- icon_key(user_id, game),
         :ok <- check_icon(image) do
      case Redix.command(:redix, ["SET", key, image, "EX", Integer.to_string(@icon_ttl_seconds)]) do
        {:ok, _} -> :ok
        {:error, _} -> {:error, :unavailable}
      end
    end
  end

  def put_icon(_user, _game, _image), do: {:error, :invalid_image}

  @doc "The icon `user_id` sent for `game`: `{:ok, binary}` or `{:error, :not_found}`."
  def get_icon(user_id, game) when is_binary(user_id) and is_binary(game) do
    with {:ok, _} <- Ecto.UUID.cast(user_id),
         {:ok, key} <- icon_key(user_id, game),
         {:ok, image} when is_binary(image) <- Redix.command(:redix, ["GET", key]) do
      {:ok, image}
    else
      _ -> {:error, :not_found}
    end
  end

  def get_icon(_user_id, _game), do: {:error, :not_found}

  @doc "Whether `user_id` has an icon for `game` (false when Redis is down)."
  def icon?(user_id, game) do
    with {:ok, key} <- icon_key(to_string(user_id), game),
         {:ok, 1} <- Redix.command(:redix, ["EXISTS", key]) do
      true
    else
      _ -> false
    end
  end

  @doc "The picture's content type, from its first bytes."
  def content_type(<<0x89, "PNG", 0x0D, 0x0A, 0x1A, 0x0A, _::binary>>), do: "image/png"
  def content_type(<<0xFF, 0xD8, 0xFF, _::binary>>), do: "image/jpeg"
  def content_type(<<"RIFF", _size::binary-size(4), "WEBP", _::binary>>), do: "image/webp"
  def content_type(_), do: "application/octet-stream"

  defp check_icon(image) do
    cond do
      byte_size(image) > @max_icon_bytes -> {:error, :invalid_image}
      content_type(image) == "application/octet-stream" -> {:error, :invalid_image}
      true -> :ok
    end
  end

  # One key per person and game; the game's name is hashed (any text, any length).
  defp icon_key(user_id, game) when is_binary(game) do
    name = game |> UserGame.normalize_name() |> String.downcase()

    if name == "" or String.length(name) > 80 do
      {:error, :invalid_game}
    else
      hash = :crypto.hash(:sha256, name) |> Base.encode16(case: :lower) |> binary_part(0, 32)
      {:ok, "game_icon:#{String.downcase(user_id)}:#{hash}"}
    end
  end

  defp icon_key(_user_id, _game), do: {:error, :invalid_game}

  # ---------------------------------------------------------------------------
  # Presence
  # ---------------------------------------------------------------------------

  @doc """
  Adds the pictures to `game` (what `Profiles.presence_character/3` shares): `steam_app_id`
  when the app sent a valid one, and `icon: true` when the app says it sent the icon and the
  server really has it. `nil` stays `nil`.
  """
  def decorate(nil, _user_id, _payload), do: nil

  def decorate(%{game: name} = game, user_id, payload) when is_map(payload) do
    game
    |> then(fn g ->
      case steam_app_id(Map.get(payload, "steam_app_id")) do
        {:ok, id} -> Map.put(g, :steam_app_id, id)
        :error -> g
      end
    end)
    |> then(fn g ->
      if Map.get(payload, "has_icon") == true and icon?(user_id, name), do: Map.put(g, :icon, true), else: g
    end)
  end

  def decorate(game, _user_id, _payload), do: game

  @doc "A Steam app id as sent by a client: `{:ok, integer}` or `:error`."
  def steam_app_id(id) when is_integer(id) and id > 0 and id < @max_steam_app_id, do: {:ok, id}

  def steam_app_id(id) when is_binary(id) do
    case Integer.parse(id) do
      {n, ""} -> steam_app_id(n)
      _ -> :error
    end
  end

  def steam_app_id(_), do: :error

  # ---------------------------------------------------------------------------
  # Steam cover
  # ---------------------------------------------------------------------------

  @doc """
  The address of the Steam cover (`header_image`, 460×215) of `app_id`.
  Returns `{:ok, url}`, `{:error, :not_found}` or `{:error, :unavailable}` (Steam did not answer).
  """
  def steam_header(app_id) do
    with {:ok, id} <- steam_app_id(app_id) do
      key = "steam_header:#{id}"

      case Redix.command(:redix, ["GET", key]) do
        {:ok, "none"} -> {:error, :not_found}
        {:ok, url} when is_binary(url) -> {:ok, url}
        _ -> fetch_steam_header(id, key)
      end
    else
      :error -> {:error, :not_found}
    end
  end

  defp fetch_steam_header(id, key) do
    opts =
      Keyword.merge(
        [params: [appids: id, filters: "basic"], receive_timeout: 6_000, retry: false],
        Application.get_env(:dissonance, :steam_http, [])
      )

    case Req.get("https://store.steampowered.com/api/appdetails", opts) do
      {:ok, %{status: 200, body: %{} = body}} ->
        case get_in(body, [to_string(id), "data", "header_image"]) do
          url when is_binary(url) ->
            if steam_image?(url) do
              cache(key, url, @steam_ttl_seconds)
              {:ok, url}
            else
              cache(key, "none", @steam_missing_ttl_seconds)
              {:error, :not_found}
            end

          _ ->
            cache(key, "none", @steam_missing_ttl_seconds)
            {:error, :not_found}
        end

      _ ->
        {:error, :unavailable}
    end
  end

  # Only Steam's own image hosts: the address is sent to browsers as a redirect.
  defp steam_image?(url) do
    case URI.parse(url) do
      %URI{scheme: "https", host: host} when is_binary(host) -> String.ends_with?(host, ".steamstatic.com")
      _ -> false
    end
  end

  defp cache(key, value, ttl), do: Redix.command(:redix, ["SET", key, value, "EX", Integer.to_string(ttl)])
end
