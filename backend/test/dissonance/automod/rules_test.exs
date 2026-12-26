defmodule Dissonance.AutoMod.RulesTest do
  use ExUnit.Case, async: true

  alias Dissonance.AutoMod.Rules

  defp cats(content, opts \\ []), do: Rules.check(content, opts).flags |> Enum.map(&elem(&1, 0))

  test "the owner's banned words, whole words, whatever the case, accents or numbers" do
    assert cats("Que MERDÃO esse jogo", words: ["merdão"]) == ["words"]
    assert cats("m3rdao total", words: ["merdão"]) == ["words"]
    assert cats("a merdaoteca abriu", words: ["merdão"]) == []
    assert cats("vende conta de lol aqui", words: ["vende conta"]) == ["words"]
    assert cats("nada a ver", words: []) == []
  end

  test "look-alike links of Discord and Steam are scams; the real sites are not" do
    assert cats("ganhei! https://dlscord.com/gift/abc") == ["scam"]
    assert cats("olha https://disc0rd-nitro.xyz/claim") == ["scam"]
    assert cats("trade aqui steamcommunlty.ru/tradeoffer") == ["scam"]
    assert cats("free nitro for everyone") == ["scam"]
    assert cats("entra https://discord.gg/abc e https://cdn.discordapp.com/x.png") == []
    assert cats("meu perfil https://steamcommunity.com/id/ana") == []
  end

  test "the same message a third time in a minute is spam" do
    assert cats("compre já", recent: ["compre já", "COMPRE JÁ "]) == ["spam"]
    assert cats("compre já", recent: ["compre já"]) == []
  end

  test "mass mentions" do
    assert cats("@everyone olha isso") == ["mentions"]
    assert cats("@a1 @b2 @c3 @d4 @e5 @f6 bora") == ["mentions"]
    assert cats("@ana @bruno bora jogar") == []
  end

  test "insults, threats and slurs only make a message suspect, also written in numbers" do
    assert Rules.check("vou te matar amanhã").suspect
    assert Rules.check("seu 1d10t4").suspect
    assert Rules.check("kill yourself").suspect
    refute Rules.check("bora jogar uma ranked hoje?").suspect
    refute Rules.check("gg wp, boa partida").suspect
    assert Rules.check("vou te matar amanhã").flags == []
  end
end
