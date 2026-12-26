defmodule Dissonance.NamesTest do
  use ExUnit.Case, async: true

  alias Dissonance.Names

  doctest Dissonance.Names

  describe "tame/1" do
    test "keeps at most two stacked accents on each letter" do
      zalgo = "S\u0301\u0302\u0303\u0304\u0305e\u0360\u0361\u0362j"
      assert Names.tame(zalgo) == "S\u0301\u0302e\u0360\u0361j"
    end

    test "leaves real accents alone, Vietnamese two-mark letters included" do
      for name <- ["José", "Ana Lúcia", "Nguyễn", "Nguye\u0302\u0303n", "Ελληνικά", "日本語", "😀 Gamer"] do
        assert Names.tame(name) == name
      end
    end

    test "leaves the marks of other scripts alone" do
      # Devanagari vowel signs are not in the generic blocks.
      assert Names.tame("हिन\u094Dदी") == "हिन\u094Dदी"
    end

    test "drops accents with no letter before them" do
      assert Names.tame("\u0301\u0302\u0303Ana") == "Ana"
    end

    test "drops invisible and control characters, keeping emoji joiners" do
      assert Names.tame("A\u200Bn\uFEFFa") == "Ana"
      assert Names.tame("\u202Eana") == "ana"
      assert Names.tame("Ana\u0007") == "Ana"
      family = "👨\u200D👩\u200D👧"
      assert Names.tame("Família " <> family) == "Família " <> family
    end

    test "trims, and a name of only invisible characters becomes empty" do
      assert Names.tame("  Ana  ") == "Ana"
      assert Names.tame("\u200B\u200B") == ""
    end

    test "returns what is not a string as is" do
      assert Names.tame(nil) == nil
    end
  end

  describe "changesets" do
    @zalgo "S\u0301\u0302\u0303\u0304ej"
    @tamed "S\u0301\u0302ej"

    test "a display name is cleaned when it is saved" do
      cs = Dissonance.Accounts.User.update_changeset(%Dissonance.Accounts.User{}, %{"display_name" => @zalgo})
      assert Ecto.Changeset.get_change(cs, :display_name) == @tamed
    end

    test "a display name of only invisible characters is refused" do
      cs = Dissonance.Accounts.User.update_changeset(%Dissonance.Accounts.User{}, %{"display_name" => "\u200B"})
      refute cs.valid?
      assert cs.errors[:display_name]
    end

    test "server, channel and role names are cleaned" do
      server = Dissonance.Servers.Server.changeset(%Dissonance.Servers.Server{}, %{"name" => @zalgo})
      assert Ecto.Changeset.get_change(server, :name) == @tamed

      channel = Dissonance.Channels.Channel.changeset(%Dissonance.Channels.Channel{}, %{"name" => @zalgo})
      assert Ecto.Changeset.get_change(channel, :name) == @tamed

      role = Dissonance.Servers.Role.changeset(%Dissonance.Servers.Role{}, %{"name" => @zalgo})
      assert Ecto.Changeset.get_change(role, :name) == @tamed
    end
  end
end
