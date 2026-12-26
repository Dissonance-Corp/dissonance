defmodule Dissonance.WowArmoryTest do
  # Not async: o desvio de HTTP vem do env da aplicação.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.WowArmory

  setup do
    Application.put_env(:dissonance, :armory_http, plug: {Req.Test, Dissonance.WowArmory})

    case Redix.command(:redix, ["KEYS", "wowarmory:*"]) do
      {:ok, [_ | _] = keys} -> Redix.command(:redix, ["DEL" | keys])
      _ -> :ok
    end

    on_exit(fn -> Application.delete_env(:dissonance, :armory_http) end)
    :ok
  end

  defp page(character, summary \\ nil) do
    state = %{"character" => character}
    state = if summary, do: Map.put(state, "summary", summary), else: state
    model = %{"reactMounts" => [%{"initialState" => state}]}

    ~s(<html><head></head><body><script id="model">model = #{Jason.encode!(model)};</script><script src="x.js"></script></body></html>)
  end

  defp character do
    %{
      "name" => "Merma",
      "surname" => "Coisa",
      "level" => 17,
      "averageItemLevel" => 9,
      "race" => %{"name" => "Morto-vivo", "enum" => "UNDEAD"},
      "class" => %{"name" => "Guerreiro", "enum" => "WARRIOR"},
      "faction" => %{"name" => "Horda", "enum" => "HORDE"},
      "guild" => %{"name" => "Hordem e Caos"},
      "ruleset" => %{"name" => "JxJ"},
      "render" => %{
        "background" => %{"url" => "https://render.worldofwarcraft.com/bg.jpg"},
        "foreground" => %{"url" => "https://evil.example.com/steal.png"},
        "foregroundFallback" => %{"url" => "https://render.worldofwarcraft.com/fb.png"}
      },
      "gear" => %{
        "chest" => %{
          "id" => 3283,
          "name" => "Túnica Encadeada de Batalha",
          "slot" => %{"type" => "CHEST", "name" => "Torso"},
          "quality" => %{"type" => "UNCOMMON", "name" => "Incomum"},
          "media" => %{
            "content" => %{
              "assets" => [
                %{"key" => "icon", "value" => "https://render.worldofwarcraft.com/icons/56/1.jpg"}
              ]
            }
          },
          "binding" => %{"name" => "Vincula-se quando equipado"},
          "armor" => %{"value" => 129},
          "stats" => [
            %{
              "display" => %{"display_string" => "+2 Força", "color" => %{"r" => 0, "g" => 255, "b" => 0}},
              "is_equip_bonus" => true
            }
          ],
          "level" => %{"value" => 13, "display_string" => "Nível do Item: 13"},
          "durability" => %{"display_string" => "Durabilidade 28 / 70"}
        },
        "broken" => %{"id" => 1}
      }
    }
  end

  test "locale mapeia o idioma da interface" do
    assert WowArmory.locale("pt-BR") == "pt-br"
    assert WowArmory.locale("en") == "en-us"
    assert WowArmory.locale("zh-CN") == "zh-cn"
    assert WowArmory.locale("xx") == "en-us"
    assert WowArmory.locale(nil) == "en-us"
  end

  test "parse_page guarda só os campos conhecidos e só imagens da Blizzard" do
    assert {:ok, data} = WowArmory.parse_page(page(character()), "merma-coisa", "pt-br")

    assert data["name"] == "Merma"
    assert data["surname"] == "Coisa"
    assert data["level"] == 17
    assert data["classEnum"] == "WARRIOR"
    assert data["faction"] == "HORDE"
    assert data["guild"] == "Hordem e Caos"
    assert data["ruleset"] == "JxJ"
    assert data["url"] =~ "/pt-br/forever/us/armory/character/merma-coisa"

    # a imagem de outro host é descartada e cai no fallback da Blizzard
    assert data["render"]["foreground"] == "https://render.worldofwarcraft.com/fb.png"
    assert data["render"]["background"] == "https://render.worldofwarcraft.com/bg.jpg"

    assert [item] = data["items"]
    assert item["slot"] == "CHEST"
    assert item["name"] == "Túnica Encadeada de Batalha"
    assert item["quality"] == "UNCOMMON"
    assert item["icon"] == "https://render.worldofwarcraft.com/icons/56/1.jpg"
    assert item["armor"] == 129
    assert item["itemLevel"] == 13
    assert [%{"text" => "+2 Força", "color" => [0, 255, 0], "equip" => true}] = item["stats"]
  end

  test "parse_page traz talentos, profissões e JxJ, só com campos conhecidos e imagens da Blizzard" do
    icon = "https://render.worldofwarcraft.com/forever-us/icons/56/1.jpg"

    c =
      Map.merge(character(), %{
        "specs" => [
          %{
            "id" => "arms",
            "name" => "Armas",
            "active" => true,
            "spentPoints" => 3,
            "icon" => %{"url" => icon},
            "talents" => [
              %{
                "id" => 135_489,
                "name" => "Golpe Heroico Aprimorado",
                "rank" => 3,
                "description" => "Reduz o custo.",
                "icon" => %{"url" => icon},
                "cast" => "Passivo"
              },
              %{"id" => "sem-id", "name" => "quebrado"}
            ]
          }
        ],
        "professions" => %{
          "primaries" => [
            %{
              "id" => 186,
              "name" => "Mining",
              "icon" => %{"url" => "https://evil.example.com/x.png"},
              "description" => "Minérios.",
              "tiers" => [%{"skillPoints" => 91, "maxSkillPoints" => 150}]
            }
          ],
          "secondaries" => [%{"id" => 185, "name" => "Cooking", "tiers" => []}]
        }
      })

    summary = %{
      "pvp" => %{
        "honorableKills" => %{"value" => 3},
        "rank" => %{"value" => 1},
        "ratings" => %{
          "2v2" => %{"rating" => 1500, "winCount" => 4, "lossCount" => 2, "tier" => %{"id" => 1}},
          "desconhecido" => %{"rating" => 9}
        }
      }
    }

    assert {:ok, data} = WowArmory.parse_page(page(c, summary), "merma-coisa", "pt-br")

    assert [spec] = data["specs"]
    assert spec["id"] == "arms"
    assert spec["active"] == true
    assert spec["spentPoints"] == 3
    assert spec["icon"] == icon
    assert [talent] = spec["talents"]
    assert talent["id"] == 135_489
    assert talent["rank"] == 3
    assert talent["description"] == "Reduz o custo."
    refute Map.has_key?(talent, "cast")

    assert [mining] = data["professions"]["primaries"]
    assert mining["name"] == "Mining"
    assert mining["skill"] == 91
    assert mining["max"] == 150
    # imagem de outro host é descartada
    assert mining["icon"] == nil
    assert [%{"name" => "Cooking", "skill" => 0, "max" => 0}] = data["professions"]["secondaries"]

    assert %{"honorableKills" => 3, "rank" => 1, "ratings" => [rating]} = data["pvp"]
    assert rating == %{"bracket" => "2v2", "rating" => 1500, "wins" => 4, "losses" => 2}
  end

  test "parse_page sem talentos, profissões nem JxJ devolve listas vazias" do
    assert {:ok, data} = WowArmory.parse_page(page(character()), "merma-coisa", "pt-br")
    assert data["specs"] == []
    assert data["professions"] == %{"primaries" => [], "secondaries" => []}
    assert data["pvp"] == nil
  end

  test "parse_page falha quando o formato da página muda" do
    assert {:error, :unavailable} = WowArmory.parse_page("<html>nada</html>", "x", "en-us")
    assert {:error, :unavailable} = WowArmory.parse_page(~s(<script id="model">model = {oops};</script>), "x", "en-us")
    assert {:error, :unavailable} = WowArmory.parse_page(page(%{"name" => "", "level" => 1}), "x", "en-us")
  end

  defp result(slug, name, surname, class, race, level) do
    %{
      "slug" => slug,
      "name" => name,
      "surname" => surname,
      "level" => level,
      "class" => %{"enum" => class},
      "race" => %{"enum" => race}
    }
  end

  defp search_page(results) do
    model = %{"enum" => "CHARACTER", "results" => results, "page" => %{"page" => 1, "total" => 1}}
    ~s(<script id="model">model = #{Jason.encode!(model)};</script>)
  end

  # Responde a busca (character?q=) e a página do personagem, como o Armory.
  defp stub_armory(results) do
    Req.Test.stub(Dissonance.WowArmory, fn conn ->
      assert conn.host == "worldofwarcraft.blizzard.com"
      assert [ua] = Plug.Conn.get_req_header(conn, "user-agent")
      assert ua =~ "Dissonance"

      # A busca é sempre em en-us; a página do personagem vem no idioma pedido.
      case String.split(conn.request_path, "/", trim: true) do
        ["en-us", "forever", "us", "armory", "character"] ->
          Req.Test.html(conn, search_page(results))

        [_locale, "forever", "us", "armory", "character", slug] ->
          Req.Test.html(conn, page(Map.put(character(), "slug", slug)))

        _ ->
          Plug.Conn.send_resp(conn, 404, "nope")
      end
    end)
  end

  defp mine(over \\ %{}) do
    Map.merge(%{"name" => "Merma", "classFile" => "WARRIOR", "raceFile" => "Scourge", "level" => 17}, over)
  end

  test "fetch acha o personagem pelo nome, classe e raça, sem o jogador configurar nada" do
    stub_armory([
      result("merma-coisa", "Merma", "Coisa", "WARRIOR", "UNDEAD", 17),
      result("merma-mage", "Merma", "Mage", "MAGE", "UNDEAD", 17),
      result("mermaid-ariel", "Mermaid", "Ariel", "WARRIOR", "UNDEAD", 17)
    ])

    assert {:ok, %{"name" => "Merma", "url" => url}} = WowArmory.fetch(Ecto.UUID.generate(), mine(), "pt-BR")
    assert url =~ "/pt-br/forever/us/armory/character/merma-coisa"
  end

  test "fetch desempata homônimos pela raça e pelo nível, e não chuta quando não dá" do
    stub_armory([
      result("lucas-a", "Lucas", "A", "WARRIOR", "HUMAN", 17),
      result("lucas-b", "Lucas", "B", "WARRIOR", "UNDEAD", 30),
      result("lucas-c", "Lucas", "C", "WARRIOR", "UNDEAD", 18)
    ])

    me = mine(%{"name" => "Lucas"})
    assert {:ok, %{"url" => url}} = WowArmory.fetch(Ecto.UUID.generate(), me, "en")
    assert url =~ "lucas-c"

    # dois com a mesma raça e o mesmo nível: ambíguo, melhor não mostrar o personagem errado
    stub_armory([
      result("lucio-x", "Lucio", "X", "WARRIOR", "UNDEAD", 17),
      result("lucio-y", "Lucio", "Y", "WARRIOR", "UNDEAD", 17)
    ])

    assert {:error, :not_found} = WowArmory.fetch(Ecto.UUID.generate(), mine(%{"name" => "Lucio"}), "en")
  end

  test "fetch não acha quem não aparece na busca" do
    stub_armory([result("outro-nome", "Outro", "Nome", "WARRIOR", "UNDEAD", 17)])
    assert {:error, :not_found} = WowArmory.fetch(Ecto.UUID.generate(), mine(), "en")
    assert {:error, :not_found} = WowArmory.fetch(Ecto.UUID.generate(), %{"name" => "", "classFile" => "MAGE"}, "en")
  end

  test "fetch distingue Armory fora do ar de personagem inexistente" do
    Req.Test.stub(Dissonance.WowArmory, fn conn -> Plug.Conn.send_resp(conn, 403, "no") end)
    assert {:error, :unavailable} = WowArmory.fetch(Ecto.UUID.generate(), mine(), "en")
  end
end