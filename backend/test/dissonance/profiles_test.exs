defmodule Dissonance.ProfilesTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Friendships
  alias Dissonance.Profiles
  alias Dissonance.Profiles.{UserGame, UserWowCharacter}
  alias Dissonance.Servers

  defp insert_user(overrides \\ %{}) do
    n = System.unique_integer([:positive])

    attrs =
      Map.merge(
        %{email: "prof_#{n}@example.com", google_sub: "prof_sub_#{n}", display_name: "Prof #{n}"},
        overrides
      )

    %User{} |> User.changeset(attrs) |> Repo.insert!()
  end

  defp enable_sharing(user) do
    {:ok, user} = Accounts.update_user(user, %{show_game_activity: true})
    user
  end

  # Moves the stored heartbeat into the past so the next one is accepted.
  # The remembered WoW characters age along with it.
  defp age_game(user, name, seconds) do
    game = Repo.get_by!(UserGame, user_id: user.id, name: name)
    past = DateTime.utc_now() |> DateTime.add(-seconds, :second) |> DateTime.truncate(:second)

    Repo.update_all(from(c in UserWowCharacter, where: c.user_id == ^user.id),
      set: [last_seen_at: past]
    )

    game |> Ecto.Changeset.change(last_seen_at: past) |> Repo.update!()
  end

  describe "game activity" do
    test "is on for a new account, and off stores nothing" do
      user = insert_user()
      assert user.show_game_activity
      {:ok, user} = Accounts.update_user(user, %{show_game_activity: false})

      assert Profiles.record_activity(user, "Counter-Strike 2") == :ignored
      assert Repo.aggregate(UserGame, :count) == 0
    end

    test "records a game once sharing is enabled" do
      user = insert_user() |> enable_sharing()

      assert {:ok, %UserGame{name: "Counter-Strike 2", total_seconds: 0}} =
               Profiles.record_activity(user, "Counter-Strike 2")
    end

    test "credits the elapsed time between heartbeats" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "Dota 2")
      age_game(user, "Dota 2", 30)

      # `age_game` and `record_activity` each read the clock (truncated to the
      # second); crossing a second boundary between them makes the gap 31.
      assert {:ok, %UserGame{total_seconds: credited}} = Profiles.record_activity(user, "Dota 2")
      assert credited in 30..31
    end

    test "caps the credit of a single heartbeat" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "Dota 2")
      age_game(user, "Dota 2", 80)

      assert {:ok, %UserGame{total_seconds: 60}} = Profiles.record_activity(user, "Dota 2")
    end

    test "does not credit a long gap (new session)" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "Dota 2")
      age_game(user, "Dota 2", 3600)

      assert {:ok, %UserGame{total_seconds: 0}} = Profiles.record_activity(user, "Dota 2")
    end

    test "ignores heartbeats that arrive too fast" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "Dota 2")
      age_game(user, "Dota 2", 5)

      assert {:ok, %UserGame{total_seconds: 0}} = Profiles.record_activity(user, "Dota 2")
    end

    test "rejects empty and oversized names, and cleans control characters" do
      user = insert_user() |> enable_sharing()

      assert {:error, :invalid_game} = Profiles.record_activity(user, "   ")
      assert {:error, :invalid_game} = Profiles.record_activity(user, String.duplicate("a", 81))

      assert {:ok, %UserGame{name: "Half Life"}} = Profiles.record_activity(user, "Half\n\tLife")
    end

    test "limits how many distinct games are stored" do
      user = insert_user() |> enable_sharing()
      for i <- 1..100, do: {:ok, _} = Profiles.record_activity(user, "Game #{i}")

      assert {:error, :too_many_games} = Profiles.record_activity(user, "One more")
    end

    test "clear_games removes the whole history" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "A")
      {:ok, _} = Profiles.record_activity(user, "B")

      assert Profiles.clear_games(user) == 2
      assert Repo.aggregate(UserGame, :count) == 0
    end

    test "top_games orders by play time and playing_now uses recent heartbeats" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "Short")
      age_game(user, "Short", 10)
      {:ok, _} = Profiles.record_activity(user, "Long")
      age_game(user, "Long", 50)
      {:ok, _} = Profiles.record_activity(user, "Long")

      assert [%{name: "Long"}] = Profiles.top_games(user)
      assert %UserGame{name: "Long"} = Profiles.playing_now(user)

      age_game(user, "Long", 600)
      age_game(user, "Short", 600)
      assert Profiles.playing_now(user) == nil
    end
  end

  describe "WoW character" do
    @character %{
      "name" => "Assefalu",
      "realm" => "Forever",
      "race" => "Morto-vivo",
      "raceFile" => "Scourge",
      "class" => "Mago",
      "classFile" => "MAGE",
      "level" => 10,
      "faction" => "Horde",
      "zone" => "Thousand Needles",
      "subzone" => "Freewind Post"
    }

    test "is kept on the game and shown in the profile" do
      me = insert_user()
      other = insert_user() |> enable_sharing()
      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, other)

      assert {:ok, %UserGame{}} = Profiles.record_activity(other, "World of Warcraft", @character)
      age_game(other, "World of Warcraft", 40)
      assert {:ok, _} = Profiles.record_activity(other, "World of Warcraft", %{@character | "level" => 11})

      assert {:ok, %{games: [%{name: "World of Warcraft", character: character}]}} =
               Profiles.get_profile(me, other.id)

      assert character["name"] == "Assefalu"
      assert character["classFile"] == "MAGE"
      assert character["level"] == 11
      assert character["zone"] == "Thousand Needles"
    end

    test "an invalid character is ignored and the previous one stays" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "World of Warcraft", @character)
      age_game(user, "World of Warcraft", 20)

      assert {:ok, %UserGame{details: %{"name" => "Assefalu"}}} =
               Profiles.record_activity(user, "World of Warcraft", %{@character | "classFile" => "HACKER"})
    end

    test "nothing is stored while sharing is off" do
      {:ok, user} = Accounts.update_user(insert_user(), %{show_game_activity: false})
      assert Profiles.record_activity(user, "World of Warcraft", @character) == :ignored
      assert Repo.aggregate(UserGame, :count) == 0
    end

    test "the profile lists every character the player used, most recent first" do
      me = insert_user()
      other = insert_user() |> enable_sharing()
      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, other)

      {:ok, _} = Profiles.record_activity(other, "World of Warcraft", @character)
      age_game(other, "World of Warcraft", 40)
      {:ok, _} = Profiles.record_activity(other, "World of Warcraft", %{@character | "name" => "Segundo", "classFile" => "ROGUE"})

      assert {:ok, %{wowCharacters: [first, second]}} = Profiles.get_profile(me, other.id)
      assert first.character["name"] == "Segundo"
      assert first.playingNow
      assert second.character["name"] == "Assefalu"
      assert is_binary(first.key) and first.key != second.key
    end

    test "the same character reporting again updates its entry instead of adding one" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "World of Warcraft", @character)
      age_game(user, "World of Warcraft", 40)
      {:ok, _} = Profiles.record_activity(user, "World of Warcraft", %{@character | "level" => 12})

      assert {:ok, %{wowCharacters: [%{character: %{"level" => 12}}]}} = Profiles.get_profile(user, user.id)
    end

    test "the other characters the addon saved join the list, without overriding the one played now" do
      me = insert_user()
      other = insert_user() |> enable_sharing()
      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, other)

      now = System.os_time(:second)
      played_now = Map.put(@character, "at", now)
      stale_self = Map.merge(@character, %{"at" => now - 3600, "level" => 3})
      alt = Map.merge(@character, %{"name" => "Fragoso", "classFile" => "PALADIN", "level" => 30, "at" => now - 1800})
      bad = %{@character | "name" => "Ruim", "classFile" => "HACKER"}
      no_date = %{@character | "name" => "SemData"}

      assert {:ok, _} =
               Profiles.record_activity(other, "World of Warcraft", played_now, [stale_self, alt, bad, no_date, "x"])

      assert {:ok, %{wowCharacters: [first, second]}} = Profiles.get_profile(me, other.id)
      assert first.character["name"] == "Assefalu"
      assert first.character["level"] == 10
      assert first.playingNow
      assert second.character["name"] == "Fragoso"
      refute second.playingNow
    end

    test "other characters never get a date in the future, and a bad list is ignored" do
      user = insert_user() |> enable_sharing()
      now = System.os_time(:second)
      future = %{@character | "name" => "Futuro"} |> Map.put("at", now + 3600)

      assert {:ok, _} = Profiles.record_activity(user, "World of Warcraft", Map.put(@character, "at", now), "nao-e-lista")
      assert {:ok, _} = Profiles.record_activity(user, "World of Warcraft", Map.put(@character, "at", now), [future])

      assert {:ok, %{wowCharacters: list}} = Profiles.get_profile(user, user.id)
      assert length(list) == 2
    end

    test "only the most recent characters are remembered" do
      user = insert_user() |> enable_sharing()

      for n <- 1..22 do
        {:ok, _} = Profiles.record_activity(user, "World of Warcraft", %{@character | "name" => "Alt#{n}"})
        age_game(user, "World of Warcraft", 40)
      end

      assert {:ok, %{wowCharacters: list}} = Profiles.get_profile(user, user.id)
      assert length(list) == 20
    end

    test "wow_character/3 picks one of the target's characters by key and nothing else" do
      me = insert_user()
      other = insert_user() |> enable_sharing()
      stranger = insert_user()
      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, other)

      {:ok, _} = Profiles.record_activity(other, "World of Warcraft", @character)
      age_game(other, "World of Warcraft", 40)
      {:ok, _} = Profiles.record_activity(other, "World of Warcraft", %{@character | "name" => "Segundo"})

      {:ok, %{wowCharacters: list}} = Profiles.get_profile(me, other.id)
      old = Enum.find(list, &(&1.character["name"] == "Assefalu"))

      assert {:ok, %{"name" => "Segundo"}} = Profiles.wow_character(me, other.id)
      assert {:ok, %{"name" => "Assefalu"}} = Profiles.wow_character(me, other.id, old.key)
      assert {:error, :not_found} = Profiles.wow_character(me, other.id, "inventado-reino")
      assert {:error, :not_found} = Profiles.wow_character(stranger, other.id, old.key)
    end

    test "clearing the history also forgets the characters" do
      user = insert_user() |> enable_sharing()
      {:ok, _} = Profiles.record_activity(user, "World of Warcraft", @character)

      Profiles.clear_games(user)

      assert {:ok, %{wowCharacters: []}} = Profiles.get_profile(user, user.id)
      assert {:error, :not_found} = Profiles.wow_character(user, user.id)
    end

    test "a profile with sharing off lists no characters" do
      me = insert_user()
      other = insert_user() |> enable_sharing()
      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, other)
      {:ok, _} = Profiles.record_activity(other, "World of Warcraft", @character)
      {:ok, other} = Accounts.update_user(other, %{show_game_activity: false})

      assert {:ok, %{wowCharacters: []}} = Profiles.get_profile(me, other.id)
      assert {:error, :not_found} = Profiles.wow_character(me, other.id)
    end

    test "sanitize_character checks the fields and caps the text" do
      assert {:ok, %{"classFile" => "MAGE"}} = Profiles.sanitize_character(%{@character | "classFile" => "mage"})
      assert :error = Profiles.sanitize_character(%{@character | "level" => 0})
      assert :error = Profiles.sanitize_character(%{@character | "level" => 201})
      assert :error = Profiles.sanitize_character(%{@character | "level" => "10"})
      assert :error = Profiles.sanitize_character(%{@character | "name" => "  "})
      assert :error = Profiles.sanitize_character(nil)
      assert :error = Profiles.sanitize_character("x")

      {:ok, clean} =
        Profiles.sanitize_character(%{@character | "zone" => String.duplicate("z", 200), "raceFile" => "<img>"})

      assert String.length(clean["zone"]) == 60
      assert clean["raceFile"] == ""
      refute Map.has_key?(clean, "evil")

      {:ok, only_known} = Profiles.sanitize_character(Map.put(@character, "evil", "x"))
      refute Map.has_key?(only_known, "evil")
    end

    test "sanitize_character keeps when the game saved the character, only if plausible" do
      now = System.os_time(:second)

      assert {:ok, %{"at" => ^now}} = Profiles.sanitize_character(Map.put(@character, "at", now))

      for bad <- ["123", 5, now + 10 * 86_400, 1.5, nil] do
        {:ok, clean} = Profiles.sanitize_character(Map.put(@character, "at", bad))
        refute Map.has_key?(clean, "at")
      end
    end

    test "presence_character shares when the game saved the character" do
      on = insert_user() |> enable_sharing()
      now = System.os_time(:second)

      shared = Profiles.presence_character(on, "World of Warcraft", Map.put(@character, "at", now))
      assert shared.updated_at == now
      refute Map.has_key?(Profiles.presence_character(on, "World of Warcraft", @character), :updated_at)
    end

    test "presence_character shares the card fields (not the realm), and only with sharing on" do
      on = insert_user() |> enable_sharing()
      {:ok, off} = Accounts.update_user(insert_user(), %{show_game_activity: false})

      shared = Profiles.presence_character(on, "World of Warcraft", @character)

      assert shared == %{
               game: "World of Warcraft",
               name: "Assefalu",
               race: "Morto-vivo",
               race_file: "Scourge",
               class_file: "MAGE",
               level: 10,
               faction: "Horde",
               zone: "Thousand Needles"
             }

      assert Profiles.presence_character(off, "World of Warcraft", @character) == nil
      assert Profiles.presence_character(off, "Dota 2", nil) == nil
      assert Profiles.presence_character(on, nil, @character) == nil

      # Any game shows its name; without a valid character, only the name.
      assert Profiles.presence_character(on, "Dota 2", nil) == %{game: "Dota 2"}
      assert Profiles.presence_character(on, "World of Warcraft", nil) == %{game: "World of Warcraft"}
      assert Profiles.presence_character(on, "World of Warcraft", %{"name" => "x"}) == %{game: "World of Warcraft"}
    end
  end

  describe "get_profile/2" do
    test "a user can see their own profile" do
      me = insert_user()
      assert {:ok, %{isSelf: true, id: id}} = Profiles.get_profile(me, me.id)
      assert id == me.id
    end

    test "strangers without anything in common are not found" do
      assert {:error, :not_found} = Profiles.get_profile(insert_user(), insert_user().id)
    end

    test "an invalid id is not found" do
      assert {:error, :not_found} = Profiles.get_profile(insert_user(), "not-a-uuid")
      assert {:error, :not_found} = Profiles.get_profile(insert_user(), Ecto.UUID.generate())
    end

    test "shows friend info, mutual friends and mutual servers" do
      me = insert_user()
      friend = insert_user()
      common = insert_user()

      for u <- [friend, common] do
        {:ok, f} = Friendships.send_request(me, u.id)
        {:ok, _} = Friendships.accept_request(u, f.id)
      end

      {:ok, f} = Friendships.send_request(friend, common.id)
      {:ok, _} = Friendships.accept_request(common, f.id)

      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, friend)

      assert {:ok, profile} = Profiles.get_profile(me, friend.id)
      assert profile.isFriend
      assert [%{id: id}] = profile.mutualFriends
      assert id == common.id
      assert [%{name: "Casa"}] = profile.mutualServers
      assert profile.friendsSince
    end

    test "people sharing only a server can see each other" do
      me = insert_user()
      other = insert_user()
      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, other)

      assert {:ok, %{isFriend: false, mutualServers: [%{name: "Casa"}]}} =
               Profiles.get_profile(me, other.id)
    end

    test "hides games unless the owner enabled sharing" do
      me = insert_user()
      other = insert_user()
      {:ok, server} = Servers.create_server(me, %{name: "Casa"})
      {:ok, _} = Servers.add_member(server, other)

      other = enable_sharing(other)
      {:ok, _} = Profiles.record_activity(other, "Dota 2")
      age_game(other, "Dota 2", 40)
      {:ok, _} = Profiles.record_activity(other, "Dota 2")

      assert {:ok, %{games: [%{name: "Dota 2", totalSeconds: seconds}], playingNow: %{name: "Dota 2"}}} =
               Profiles.get_profile(me, other.id)

      # 40, or 41 when the clock's second ticks between aging the game and reporting it again.
      assert seconds in 40..41

      {:ok, _} = Accounts.update_user(other, %{show_game_activity: false})

      assert {:ok, %{games: [], playingNow: nil, showGameActivity: false}} =
               Profiles.get_profile(me, other.id)
    end
  end

  describe "user profile fields" do
    test "bio is limited and banner color must be a hex color" do
      user = insert_user()

      assert {:ok, %User{bio: "oi"}} = Accounts.update_user(user, %{bio: "oi"})
      assert {:error, cs} = Accounts.update_user(user, %{bio: String.duplicate("x", 301)})
      assert Keyword.has_key?(cs.errors, :bio)

      assert {:ok, %User{banner_color: "#5865f2"}} = Accounts.update_user(user, %{banner_color: "#5865f2"})
      assert {:error, _} = Accounts.update_user(user, %{banner_color: "red"})
      assert {:error, _} = Accounts.update_user(user, %{banner_color: "url(javascript:x)"})
    end
  end
end
