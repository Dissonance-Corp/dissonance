defmodule Dissonance.WowArmory do
  @moduledoc """
  O personagem de World of Warcraft (Forever) no Armory oficial da Blizzard.

  A API oficial não serve os personagens do Forever, então lemos a página pública
  do Armory (`worldofwarcraft.blizzard.com/<idioma>/forever/us/armory/character/<slug>`),
  que traz o personagem num `<script id="model">`. Só o host da Blizzard é acessado,
  só um slug validado entra na URL, e do JSON ficam apenas os campos conhecidos
  (e imagens só de `render.worldofwarcraft.com`). Se o formato da página mudar, o
  resultado é `{:error, :unavailable}` e o cliente mostra um aviso, sem quebrar.

  O resultado fica em cache no Redis por alguns minutos e cada usuário tem um limite
  de consultas por minuto. Sem Redis (CI) não há cache nem limite, de propósito.
  """

  @host "worldofwarcraft.blizzard.com"
  @image_host "render.worldofwarcraft.com"
  @user_agent "Dissonance/1.0 (+https://www.dissonance.com.br)"
  @cache_ttl 600
  # Quem é o personagem (nome -> slug) quase nunca muda: guarda por mais tempo.
  @slug_ttl 21_600
  @user_limit_per_minute 30

  # Idiomas da interface -> idioma da URL do Armory (o texto dos itens vem nele).
  @locales %{
    "pt-br" => "pt-br",
    "pt" => "pt-br",
    "en-us" => "en-us",
    "en" => "en-us",
    "es-es" => "es-es",
    "es-mx" => "es-mx",
    "es" => "es-es",
    "de-de" => "de-de",
    "de" => "de-de",
    "ru-ru" => "ru-ru",
    "ru" => "ru-ru",
    "ja-jp" => "ja-jp",
    "ja" => "ja-jp",
    "ko-kr" => "ko-kr",
    "ko" => "ko-kr",
    "zh-cn" => "zh-cn",
    "zh" => "zh-cn",
    "hi-in" => "hi-in",
    "hi" => "hi-in"
  }

  @doc "Link do personagem no Armory (idioma da interface)."
  def url(slug, locale \\ "en-us"),
    do: "https://#{@host}/#{locale}/forever/us/armory/character/#{URI.encode(slug)}"

  @doc "Idioma da URL do Armory para um idioma da interface (padrão `en-us`)."
  def locale(nil), do: "en-us"
  def locale(code) when is_binary(code), do: Map.get(@locales, String.downcase(code), "en-us")
  def locale(_), do: "en-us"

  # -- consulta ----------------------------------------------------------------

  @doc """
  O personagem de WoW que o jogo informou (`character`: o que o addon leu, ver
  `Dissonance.Profiles.sanitize_character/1`) no Armory, no idioma `locale_code` da interface.

  O addon só vê o primeiro nome; o Armory identifica o personagem por nome + sobrenome. Então
  o servidor procura pelo nome na busca do Armory e escolhe, entre os resultados, o que bate
  com a classe, a raça e o nível. Ninguém precisa configurar nada.

  `{:ok, mapa}` (chaves string), ou `{:error, :not_found | :rate_limited | :unavailable}`.
  """
  def fetch(user_id, %{} = character, locale_code \\ nil) do
    locale = locale(locale_code)
    name = String.trim(character["name"] || "")
    class = norm(character["classFile"])

    if name == "" or class == "" do
      {:error, :not_found}
    else
      key = "wowarmory:#{locale}:#{String.downcase(name)}:#{class}:#{norm_race(character["raceFile"])}"

      case cache_get(key) do
        {:ok, data} ->
          {:ok, data}

        :miss ->
          with :ok <- rate_limit(user_id),
               {:ok, slug} <- resolve_slug(name, class, character),
               {:ok, html} <- get_html(url(slug, locale)),
               {:ok, data} <- parse_page(html, slug, locale) do
            cache_put(key, data)
            {:ok, data}
          end
      end
    end
  end

  # -- achar o personagem pelo nome ------------------------------------------

  # A busca devolve 100 por página, em ordem de nome (os de nome exato vêm primeiro).
  @max_search_pages 3

  defp resolve_slug(name, class, character) do
    slug_key = "wowarmory:slug:#{String.downcase(name)}:#{class}:#{norm_race(character["raceFile"])}"

    case cache_raw_get(slug_key) do
      slug when is_binary(slug) ->
        {:ok, slug}

      nil ->
        with {:ok, results} <- search(name, 1, []),
             {:ok, slug} <- pick(results, name, class, character) do
          cache_raw_put(slug_key, slug, @slug_ttl)
          {:ok, slug}
        end
    end
  end

  defp search(name, page, acc) do
    url =
      "https://#{@host}/en-us/forever/us/armory/character?q=#{URI.encode_www_form(name)}&page=#{page}"

    with {:ok, html} <- get_html(url),
         {:ok, %{"results" => results} = model} when is_list(results) <- extract_model(html) do
      acc = acc ++ results
      total = get_in(model, ["page", "total"])
      exact_only? = Enum.all?(results, &same_name?(&1, name))

      if exact_only? and is_integer(total) and page < total and page < @max_search_pages,
        do: search(name, page + 1, acc),
        else: {:ok, acc}
    else
      {:error, _} = error -> error
      _ -> {:error, :unavailable}
    end
  end

  defp same_name?(%{"name" => n}, name) when is_binary(n), do: String.downcase(n) == String.downcase(name)
  defp same_name?(_, _), do: false

  # Entre os de mesmo nome e classe: os da mesma raça (se algum) e, entre eles, o de nível mais
  # próximo. Empate ou nenhum = não dá para ter certeza, então não mostra o personagem errado.
  defp pick(results, name, class, character) do
    race = norm_race(character["raceFile"])
    level = if is_integer(character["level"]), do: character["level"], else: 0

    by_class =
      for %{} = r <- results,
          same_name?(r, name),
          norm(get_in(r, ["class", "enum"])) == class,
          valid_slug?(r["slug"]),
          do: r

    same_race = Enum.filter(by_class, &(norm_race(get_in(&1, ["race", "enum"])) == race))
    candidates = if same_race != [], do: same_race, else: by_class

    case Enum.sort_by(candidates, &level_gap(&1, level)) do
      [] ->
        {:error, :not_found}

      [only] ->
        {:ok, only["slug"]}

      [best, next | _] ->
        if level_gap(best, level) < level_gap(next, level),
          do: {:ok, best["slug"]},
          else: {:error, :not_found}
    end
  end

  defp level_gap(%{"level" => l}, level) when is_integer(l), do: abs(l - level)
  defp level_gap(_, level), do: level

  defp valid_slug?(slug), do: is_binary(slug) and slug =~ ~r/\A[\p{L}\p{N}-]{1,50}\z/u

  defp norm(value) when is_binary(value), do: value |> String.upcase() |> String.replace(~r/[\s_]/u, "")
  defp norm(_), do: ""

  # O addon manda "Scourge" para o morto-vivo; o Armory chama de UNDEAD.
  defp norm_race(value) do
    case norm(value) do
      "SCOURGE" -> "UNDEAD"
      other -> other
    end
  end

  defp get_html(url) do
    opts =
      Keyword.merge(
        [
          headers: [{"user-agent", @user_agent}, {"accept", "text/html"}],
          receive_timeout: 8_000,
          retry: false,
          redirect: false
        ],
        Application.get_env(:dissonance, :armory_http, [])
      )

    case Req.get(url, opts) do
      {:ok, %{status: 200, body: body}} when is_binary(body) ->
        {:ok, body}

      {:ok, %{status: 404}} ->
        {:error, :not_found}

      other ->
        log_failure(other)
        {:error, :unavailable}
    end
  end

  defp log_failure(result) do
    require Logger
    Logger.warning("WoW Armory request failed: #{inspect(result, limit: 5)}")
  end

  defp rate_limit(user_id) do
    key = "wowarmory:rl:#{user_id}:#{div(System.system_time(:second), 60)}"

    case Redix.pipeline(:redix, [["INCR", key], ["EXPIRE", key, "70"]]) do
      {:ok, [n, _]} when n > @user_limit_per_minute -> {:error, :rate_limited}
      _ -> :ok
    end
  end

  defp cache_get(key) do
    with {:ok, json} when is_binary(json) <- Redix.command(:redix, ["GET", key]),
         {:ok, %{} = data} <- Jason.decode(json) do
      {:ok, data}
    else
      _ -> :miss
    end
  end

  defp cache_put(key, data), do: cache_raw_put(key, Jason.encode!(data), @cache_ttl)

  defp cache_raw_get(key) do
    case Redix.command(:redix, ["GET", key]) do
      {:ok, value} when is_binary(value) -> value
      _ -> nil
    end
  end

  defp cache_raw_put(key, value, ttl) do
    Redix.command(:redix, ["SET", key, value, "EX", Integer.to_string(ttl)])
  end

  # -- página -> mapa ----------------------------------------------------------

  @doc false
  def parse_page(html, slug, locale) when is_binary(html) do
    with {:ok, model} <- extract_model(html),
         %{"character" => %{} = character} = state <- find_state(model),
         {:ok, data} <- normalize(character, pvp_source(state, character), slug, locale) do
      {:ok, data}
    else
      _ -> {:error, :unavailable}
    end
  end

  defp extract_model(html) do
    marker = ~s(<script id="model">model = )

    with {start, len} <- :binary.match(html, marker),
         rest = binary_part(html, start + len, byte_size(html) - start - len),
         {stop, _} <- :binary.match(rest, "</script>"),
         json = rest |> binary_part(0, stop) |> String.trim() |> String.trim_trailing(";"),
         {:ok, %{} = model} <- Jason.decode(json) do
      {:ok, model}
    else
      _ -> :error
    end
  end

  defp find_state(%{"reactMounts" => mounts}) when is_list(mounts) do
    Enum.find_value(mounts, fn
      %{"initialState" => %{"character" => %{}} = state} -> state
      _ -> nil
    end)
  end

  defp find_state(_), do: nil

  # As cotações de JxJ vêm no resumo; o personagem só traz as mortes honrosas e o posto.
  defp pvp_source(state, character) do
    case state do
      %{"summary" => %{"pvp" => %{} = pvp}} -> pvp
      _ -> character["pvp"]
    end
  end

  defp normalize(c, pvp_data, slug, locale) do
    name = str(c["name"], 40)
    level = c["level"]

    if name != "" and is_integer(level) do
      surname = str(c["surname"], 40)

      {:ok,
       %{
         "name" => name,
         "surname" => surname,
         "level" => level,
         "averageItemLevel" => int(c["averageItemLevel"]),
         "race" => str(get_in(c, ["race", "name"]), 60),
         "raceEnum" => str(get_in(c, ["race", "enum"]), 30),
         "class" => str(get_in(c, ["class", "name"]), 60),
         "classEnum" => str(get_in(c, ["class", "enum"]), 30),
         "faction" => str(get_in(c, ["faction", "enum"]), 20),
         "factionName" => str(get_in(c, ["faction", "name"]), 40),
         "guild" => nilify(str(get_in(c, ["guild", "name"]), 60)),
         "ruleset" => nilify(str(get_in(c, ["ruleset", "name"]), 40)),
         "updatedAt" => nilify(str(get_in(c, ["lastUpdatedTimestamp", "iso8601"]), 40)),
         "url" => url(slug, locale),
         "render" => %{
           "background" => image(get_in(c, ["render", "background", "url"])),
           "foreground" =>
             image(get_in(c, ["render", "foreground", "url"])) ||
               image(get_in(c, ["render", "foregroundFallback", "url"])),
           "shadow" => image(get_in(c, ["render", "shadow", "url"]))
         },
         "items" => items(c["gear"]),
         "specs" => specs(c["specs"]),
         "professions" => professions(c["professions"]),
         "pvp" => pvp(pvp_data)
       }}
    else
      :error
    end
  end

  # -- talentos, profissões e JxJ -------------------------------------------------

  # Only the talents with points.
  defp specs(list) when is_list(list) do
    for %{} = s <- Enum.take(list, 4) do
      %{
        "id" => str(s["id"], 40),
        "name" => str(s["name"], 60),
        "active" => s["active"] == true,
        "spentPoints" => int(s["spentPoints"]) || 0,
        "icon" => image(get_in(s, ["icon", "url"])),
        "talents" => talents(s["talents"])
      }
    end
  end

  defp specs(_), do: []

  defp talents(list) when is_list(list) do
    for %{} = t <- Enum.take(list, 60), is_integer(t["id"]) do
      %{
        "id" => t["id"],
        "name" => str(t["name"], 80),
        "rank" => int(t["rank"]) || 0,
        "description" => nilify(str(t["description"], 400)),
        "icon" => image(get_in(t, ["icon", "url"]))
      }
    end
  end

  defp talents(_), do: []

  defp professions(%{} = p) do
    %{
      "primaries" => profession_list(p["primaries"]),
      "secondaries" => profession_list(p["secondaries"])
    }
  end

  defp professions(_), do: %{"primaries" => [], "secondaries" => []}

  defp profession_list(list) when is_list(list) do
    for %{} = p <- Enum.take(list, 12), is_binary(p["name"]) do
      {skill, max} =
        case p["tiers"] do
          [%{} = tier | _] -> {int(tier["skillPoints"]) || 0, int(tier["maxSkillPoints"]) || 0}
          _ -> {0, 0}
        end

      %{
        "id" => int(p["id"]),
        "name" => str(p["name"], 60),
        "icon" => image(get_in(p, ["icon", "url"])),
        "description" => nilify(str(p["description"], 400)),
        "skill" => skill,
        "max" => max
      }
    end
  end

  defp profession_list(_), do: []

  @brackets ~w(2v2 3v3 battlegrounds shuffle blitz)

  defp pvp(%{} = p) do
    %{
      "honorableKills" => int(get_in(p, ["honorableKills", "value"])) || 0,
      "rank" => int(get_in(p, ["rank", "value"])) || 0,
      "ratings" => ratings(p["ratings"])
    }
  end

  defp pvp(_), do: nil

  defp ratings(%{} = ratings) do
    for bracket <- @brackets, %{} = r <- [ratings[bracket]] do
      %{
        "bracket" => bracket,
        "rating" => int(r["rating"]) || 0,
        "wins" => int(r["winCount"]) || 0,
        "losses" => int(r["lossCount"]) || 0
      }
    end
  end

  defp ratings(_), do: []

  defp items(%{} = gear) do
    gear
    |> Enum.sort_by(fn {key, _} -> key end)
    |> Enum.flat_map(fn
      {key, %{} = item} -> List.wrap(item(key, item))
      _ -> []
    end)
  end

  defp items(_), do: []

  defp item(key, i) do
    if is_binary(i["name"]) and is_binary(get_in(i, ["slot", "type"])) do
      %{
        "key" => str(key, 30),
        "slot" => str(get_in(i, ["slot", "type"]), 30),
        "slotName" => str(get_in(i, ["slot", "name"]), 60),
        "id" => int(i["id"]),
        "name" => str(i["name"], 120),
        "quality" => str(get_in(i, ["quality", "type"]), 20),
        "icon" => icon(i),
        "itemLevel" => int(get_in(i, ["level", "value"])),
        "itemLevelText" => nilify(str(get_in(i, ["level", "display_string"]), 60)),
        "binding" => nilify(str(get_in(i, ["binding", "name"]), 80)),
        "type" => nilify(str(get_in(i, ["inventory_type", "name"]), 60)),
        "subclass" =>
          if(i["is_subclass_hidden"] == true,
            do: nil,
            else: nilify(str(get_in(i, ["item_subclass", "name"]), 60))
          ),
        "armor" => int(get_in(i, ["armor", "value"])),
        "weapon" => weapon(i["weapon"]),
        "stats" => stats(i["stats"]),
        "spells" => texts(i["spells"], "description"),
        "enchantments" => texts(i["enchantments"], "display_string"),
        "requirement" => nilify(str(get_in(i, ["requirements", "level", "display_string"]), 60)),
        "durability" => nilify(str(get_in(i, ["durability", "display_string"]), 60)),
        "sellPrice" => sell_price(i["sell_price"])
      }
    end
  end

  defp icon(item) do
    item
    |> get_in(["media", "content", "assets"])
    |> List.wrap()
    |> Enum.find_value(fn
      %{"key" => "icon", "value" => url} -> image(url)
      _ -> nil
    end)
  end

  defp weapon(%{} = w) do
    %{
      "damage" => nilify(str(get_in(w, ["damage", "display_string"]), 80)),
      "speed" => nilify(str(get_in(w, ["attack_speed", "display_string"]), 60)),
      "dps" => nilify(str(get_in(w, ["dps", "display_string"]), 60))
    }
  end

  defp weapon(_), do: nil

  defp stats(list) when is_list(list) do
    for %{"display" => %{"display_string" => text} = display} = stat <- list,
        is_binary(text) do
      %{
        "text" => str(text, 160),
        "color" => color(display["color"]),
        "equip" => stat["is_equip_bonus"] == true
      }
    end
  end

  defp stats(_), do: []

  defp texts(list, field) when is_list(list) do
    for %{} = entry <- list, is_binary(entry[field]), do: str(entry[field], 300)
  end

  defp texts(_, _), do: []

  defp sell_price(%{"display_strings" => %{} = s}) do
    %{
      "header" => str(s["header"], 40),
      "gold" => str(s["gold"], 12),
      "silver" => str(s["silver"], 4),
      "copper" => str(s["copper"], 4)
    }
  end

  defp sell_price(_), do: nil

  defp color(%{"r" => r, "g" => g, "b" => b}) when is_integer(r) and is_integer(g) and is_integer(b),
    do: Enum.map([r, g, b], &min(max(&1, 0), 255))

  defp color(_), do: [255, 255, 255]

  # Só imagens do CDN da Blizzard, por https.
  defp image(url) when is_binary(url) do
    case URI.parse(url) do
      %URI{scheme: "https", host: @image_host} -> url
      _ -> nil
    end
  end

  defp image(_), do: nil

  defp str(value, max) when is_binary(value), do: value |> String.trim() |> String.slice(0, max)
  defp str(_, _), do: ""

  defp nilify(""), do: nil
  defp nilify(value), do: value

  defp int(n) when is_integer(n), do: n
  defp int(_), do: nil
end
