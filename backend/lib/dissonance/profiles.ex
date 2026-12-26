defmodule Dissonance.Profiles do
  @moduledoc """
  The Profiles context: the public profile of a user and the opt-in game activity.

  Game activity is reported by the desktop app. Nothing is stored while the user has
  `show_game_activity` turned off, and the history is only exposed in profiles when it is on.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Friendships.Friendship
  alias Dissonance.Profiles.{UserGame, UserWowCharacter}
  alias Dissonance.Servers.{Server, ServerMember}

  # A game counts as "playing now" while a heartbeat arrived within this window.
  @playing_window_seconds 90
  # Heartbeats closer than this are ignored, so a client cannot inflate play time.
  @min_heartbeat_gap_seconds 15
  # Longest gap credited to a single heartbeat.
  @max_credit_seconds 60
  @max_games_per_user 100
  # Personagens de WoW lembrados por usuário; ao passar disso sai o que não joga há mais tempo.
  @max_wow_characters 20
  @top_games_limit 6

  # Classes do jogo (o addon manda o nome interno, igual em qualquer idioma).
  @class_files ~w(WARRIOR PALADIN HUNTER ROGUE PRIEST SHAMAN MAGE WARLOCK DRUID DEATHKNIGHT MONK DEMONHUNTER EVOKER)

  # ---------------------------------------------------------------------------
  # Game activity
  # ---------------------------------------------------------------------------

  @doc """
  Registers that `user` is playing `game_name` right now.

  `character` is optional: what the desktop app read from the game (see `sanitize_character/1`).
  When it is valid it is kept on the game as the last seen details; when it is not, it is
  ignored and the previous details stay. `others` are the player's other characters that the
  addon saved (a list of the same shape); each valid one joins the character list, dated by
  when the game saved it, so a character not played lately still shows up in the profile.

  Returns `:ignored` when the user has not enabled game activity (nothing is stored),
  `{:ok, game}` when recorded, or `{:error, reason}`.
  """
  def record_activity(user, game_name, character \\ nil, others \\ [])

  def record_activity(%User{show_game_activity: false}, _game_name, _character, _others), do: :ignored

  def record_activity(%User{} = user, game_name, character, others) do
    name = UserGame.normalize_name(game_name)
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    result =
      cond do
        name == "" or String.length(name) > 80 ->
          {:error, :invalid_game}

        game = Repo.get_by(UserGame, user_id: user.id, name: name) ->
          heartbeat(game, now)

        Repo.aggregate(from(g in UserGame, where: g.user_id == ^user.id), :count) >= @max_games_per_user ->
          {:error, :too_many_games}

        true ->
          %UserGame{}
          |> UserGame.changeset(%{user_id: user.id, name: name, last_seen_at: now})
          |> Repo.insert()
      end

    case sanitize_character(character) do
      {:ok, details} ->
        result
        |> store_details(details)
        |> store_wow_character(user, details, now)
        |> store_other_characters(user, others, now)

      :error ->
        result
    end
  end

  defp store_details({:ok, %UserGame{details: current} = game}, details) when current != details do
    game |> Ecto.Changeset.change(details: details) |> Repo.update()
  end

  defp store_details(result, _details), do: result

  # Guarda o personagem na lista do usuário (um por nome + reino), atualizando o que já existe.
  defp store_wow_character({:ok, _game} = result, %User{id: user_id}, details, now) do
    key = character_key(details)

    case Repo.get_by(UserWowCharacter, user_id: user_id, key: key) do
      # Nada mudou e o batimento anterior é recente: não precisa escrever de novo.
      %UserWowCharacter{details: ^details, last_seen_at: seen}
      when is_struct(seen, DateTime) ->
        if DateTime.diff(now, seen, :second) >= @min_heartbeat_gap_seconds do
          upsert_wow_character(user_id, key, details, now)
        end

      %UserWowCharacter{} ->
        upsert_wow_character(user_id, key, details, now)

      nil ->
        make_room_for_wow_character(user_id)
        upsert_wow_character(user_id, key, details, now)
    end

    result
  end

  defp store_wow_character(result, _user, _details, _now), do: result

  defp upsert_wow_character(user_id, key, details, now) do
    Repo.insert(
      %UserWowCharacter{user_id: user_id, key: key, details: details, last_seen_at: now},
      on_conflict: [set: [details: details, last_seen_at: now]],
      conflict_target: [:user_id, :key]
    )
  end

  # Os outros personagens que o addon salvou: entram na lista com a data em que o jogo os
  # salvou, sem nunca sobrescrever um registro mais novo (o que está sendo jogado agora).
  defp store_other_characters({:ok, _game} = result, %User{id: user_id}, others, now) when is_list(others) do
    candidates =
      for raw <- Enum.take(others, @max_wow_characters),
          {:ok, details} <- [sanitize_character(raw)],
          is_integer(details["at"]),
          do: {character_key(details), details, details["at"] |> DateTime.from_unix!() |> min_datetime(now)}

    if candidates != [] do
      known =
        Repo.all(from c in UserWowCharacter, where: c.user_id == ^user_id, select: {c.key, c.last_seen_at})
        |> Map.new()

      for {key, details, seen} <- candidates, newer_than_known?(seen, Map.get(known, key)) do
        upsert_wow_character(user_id, key, details, seen)
      end

      trim_wow_characters(user_id, @max_wow_characters)
    end

    result
  end

  defp store_other_characters(result, _user, _others, _now), do: result

  defp min_datetime(a, b), do: if(DateTime.compare(a, b) == :gt, do: b, else: a)

  defp newer_than_known?(_seen, nil), do: true
  defp newer_than_known?(seen, current), do: DateTime.compare(seen, current) == :gt

  # Abre vaga para mais um personagem apagando o que está parado há mais tempo.
  defp make_room_for_wow_character(user_id), do: trim_wow_characters(user_id, @max_wow_characters - 1)

  # Fica só com os `keep` personagens mais recentes.
  defp trim_wow_characters(user_id, keep) do
    stale_ids =
      Repo.all(
        from c in UserWowCharacter,
          where: c.user_id == ^user_id,
          order_by: [desc: c.last_seen_at],
          offset: ^keep,
          select: c.id
      )

    if stale_ids != [] do
      Repo.delete_all(from c in UserWowCharacter, where: c.id in ^stale_ids)
    end
  end

  # Identifica o personagem dentro do usuário: nome + reino, sem diferenciar maiúsculas.
  defp character_key(details) do
    String.downcase("#{details["name"]}-#{details["realm"]}")
  end

  @doc """
  Validates a character reported by the desktop app and keeps only the known fields.

  Returns `{:ok, map}` (string keys) or `:error`. A character needs a name, a known class
  and a level from 1 to 200; text fields are cleaned and capped.
  """
  def sanitize_character(%{} = raw) do
    name = clean_text(raw["name"], 24)
    class_file = raw["classFile"] |> upcase()
    level = raw["level"]

    if name != "" and class_file in @class_files and is_integer(level) and level in 1..200 do
      character =
        %{
          "name" => name,
          "realm" => clean_text(raw["realm"], 60),
          "race" => clean_text(raw["race"], 60),
          "raceFile" => race_file(raw["raceFile"]),
          "class" => clean_text(raw["class"], 60),
          "classFile" => class_file,
          "level" => level,
          "faction" => clean_text(raw["faction"], 20),
          "zone" => clean_text(raw["zone"], 60),
          "subzone" => clean_text(raw["subzone"], 60)
        }

      {:ok, put_saved_at(character, raw["at"])}
    else
      :error
    end
  end

  def sanitize_character(_), do: :error

  # When the game last saved the character (epoch seconds; the game only writes the addon's
  # file on /reload and logout). Kept only when it is a plausible moment: after 2020 and not
  # more than a day ahead of the server's clock.
  defp put_saved_at(character, at) when is_integer(at) do
    if at > 1_577_836_800 and at <= System.os_time(:second) + 86_400 do
      Map.put(character, "at", at)
    else
      character
    end
  end

  defp put_saved_at(character, _at), do: character

  defp clean_text(value, max) when is_binary(value) do
    value |> UserGame.normalize_name() |> String.slice(0, max)
  end

  defp clean_text(_, _), do: ""

  defp upcase(value) when is_binary(value), do: String.upcase(value)
  defp upcase(_), do: ""

  defp race_file(value) when is_binary(value) do
    if value =~ ~r/^[A-Za-z]{1,24}$/, do: value, else: ""
  end

  defp race_file(_), do: ""

  @doc """
  What everyone sees in a voice channel (the icon next to the name and the card shown on
  hover), or nil. Any game shows its name; when a valid character comes with it (World of
  Warcraft), also the character name, race, class, level, faction and current map. The realm
  is not shared. Nothing is shared unless `user` turned game activity on.
  """
  def presence_character(%User{show_game_activity: true}, game, raw) when is_binary(game) do
    name = UserGame.normalize_name(game)

    if name != "" and String.length(name) <= 80 do
      case sanitize_character(raw) do
        {:ok, character} ->
          shared = %{
            game: name,
            name: character["name"],
            race: character["race"],
            race_file: character["raceFile"],
            class_file: character["classFile"],
            level: character["level"],
            faction: character["faction"],
            zone: character["zone"]
          }

          # When the game last saved it, so the card can say how old the level and map are.
          case character["at"] do
            nil -> shared
            at -> Map.put(shared, :updated_at, at)
          end

        :error ->
          %{game: name}
      end
    else
      nil
    end
  end

  def presence_character(_user, _game, _raw), do: nil

  defp heartbeat(%UserGame{} = game, now) do
    gap = DateTime.diff(now, game.last_seen_at, :second)

    cond do
      gap < @min_heartbeat_gap_seconds ->
        {:ok, game}

      # A new session (the previous heartbeat is old): start counting again without crediting the gap.
      gap > @playing_window_seconds ->
        game |> Ecto.Changeset.change(last_seen_at: now) |> Repo.update()

      true ->
        game
        |> Ecto.Changeset.change(
          last_seen_at: now,
          total_seconds: game.total_seconds + min(gap, @max_credit_seconds)
        )
        |> Repo.update()
    end
  end

  @doc "Deletes the whole game history of `user`. Returns the number of removed games."
  def clear_games(%User{id: user_id}) do
    {count, _} = Repo.delete_all(from g in UserGame, where: g.user_id == ^user_id)
    Repo.delete_all(from c in UserWowCharacter, where: c.user_id == ^user_id)
    count
  end

  @doc "Most played games of a user, longest first."
  def top_games(%User{id: user_id}, limit \\ @top_games_limit) do
    Repo.all(
      from g in UserGame,
        where: g.user_id == ^user_id and g.total_seconds > 0,
        order_by: [desc: g.total_seconds, desc: g.last_seen_at],
        limit: ^limit
    )
  end

  @doc "The game a user is playing right now, or nil."
  def playing_now(%User{id: user_id}) do
    cutoff = DateTime.add(DateTime.utc_now(), -@playing_window_seconds, :second)

    Repo.one(
      from g in UserGame,
        where: g.user_id == ^user_id and g.last_seen_at >= ^cutoff,
        order_by: [desc: g.last_seen_at],
        limit: 1
    )
  end

  # ---------------------------------------------------------------------------
  # Public profile
  # ---------------------------------------------------------------------------

  @doc """
  Builds the profile of `target` as seen by `viewer`.

  Returns `{:ok, profile}`, or `{:error, :not_found}` when the viewer has no connection
  with the target (not the same user, not a friend and no server in common).
  """
  def get_profile(%User{} = viewer, target_id) when is_binary(target_id) do
    with {:ok, _} <- Ecto.UUID.cast(target_id),
         %User{} = target <- Repo.get(User, target_id) do
      viewer_friends = friend_ids(viewer.id)
      mutual_servers = mutual_servers(viewer.id, target.id)
      is_self = viewer.id == target.id
      is_friend = target.id in viewer_friends

      if is_self or is_friend or mutual_servers != [] do
        {:ok, build_profile(viewer, target, is_self, is_friend, viewer_friends, mutual_servers)}
      else
        {:error, :not_found}
      end
    else
      _ -> {:error, :not_found}
    end
  end

  @doc """
  O personagem de WoW que o jogo de `target_id` informou (o que o addon leu), para `viewer`:
  `{:ok, character}`, ou `{:error, :not_found}` quando não há conexão (mesma regra do perfil:
  o próprio usuário, amigo ou algum servidor em comum), a atividade de jogos está desligada
  (só o dono vê) ou nenhum personagem foi informado.
  """
  def wow_character(viewer, target_id, key \\ nil)

  def wow_character(%User{} = viewer, target_id, key) when is_binary(target_id) do
    with {:ok, _} <- Ecto.UUID.cast(target_id),
         %User{} = target <- Repo.get(User, target_id),
         true <- viewer.id == target.id or target.show_game_activity,
         true <-
           viewer.id == target.id or target.id in friend_ids(viewer.id) or
             mutual_servers(viewer.id, target.id) != [],
         %{details: character} <- pick_wow_character(wow_characters(target), key) do
      {:ok, character}
    else
      _ -> {:error, :not_found}
    end
  end

  def wow_character(_viewer, _target_id, _key), do: {:error, :not_found}

  # Sem `key`, o mais recente; com `key`, só entre os personagens do próprio `target`.
  defp pick_wow_character(characters, key) when is_binary(key),
    do: Enum.find(characters, &(&1.key == key))

  defp pick_wow_character(characters, _key), do: List.first(characters)

  # Os personagens de WoW lembrados do usuário, o mais recente primeiro. Quem só tem o
  # personagem antigo (guardado no jogo, antes da lista existir) aparece com ele.
  defp wow_characters(%User{id: user_id}) do
    rows =
      Repo.all(
        from c in UserWowCharacter,
          where: c.user_id == ^user_id,
          order_by: [desc: c.last_seen_at]
      )

    case rows do
      [] -> legacy_wow_character(user_id)
      rows -> Enum.map(rows, &%{key: &1.key, details: &1.details, last_seen_at: &1.last_seen_at})
    end
  end

  defp legacy_wow_character(user_id) do
    game =
      Repo.one(
        from g in UserGame,
          where: g.user_id == ^user_id and not is_nil(g.details),
          order_by: [desc: g.last_seen_at],
          limit: 1
      )

    case game do
      %UserGame{details: %{"name" => _} = details, last_seen_at: seen} ->
        [%{key: character_key(details), details: details, last_seen_at: seen}]

      _ ->
        []
    end
  end

  defp wow_characters_json(%User{} = target) do
    cutoff = DateTime.add(DateTime.utc_now(), -@playing_window_seconds, :second)

    for c <- wow_characters(target) do
      %{
        key: c.key,
        character: c.details,
        lastPlayedAt: c.last_seen_at,
        playingNow: DateTime.compare(c.last_seen_at, cutoff) != :lt
      }
    end
  end

  defp build_profile(viewer, target, is_self, is_friend, viewer_friends, mutual_servers) do
    share_games? = is_self or target.show_game_activity

    %{
      id: target.id,
      displayName: target.display_name,
      avatarUrl: target.avatar_url,
      bio: target.bio,
      bannerColor: target.banner_color,
      memberSince: target.inserted_at,
      isSelf: is_self,
      isFriend: is_friend,
      friendsSince: if(is_friend, do: friends_since(viewer.id, target.id)),
      mutualFriends: if(is_self, do: [], else: mutual_friends(viewer_friends, target.id)),
      mutualServers: mutual_servers,
      showGameActivity: target.show_game_activity,
      playingNow: if(target.show_game_activity, do: game_json(playing_now(target))),
      games: if(share_games?, do: Enum.map(top_games(target), &game_json(&1, target.id)), else: []),
      wowCharacters: if(share_games?, do: wow_characters_json(target), else: [])
    }
  end

  defp game_json(nil), do: nil

  defp game_json(%UserGame{} = g) do
    %{
      name: g.name,
      totalSeconds: g.total_seconds,
      lastPlayedAt: g.last_seen_at,
      character: g.details
    }
  end

  # A game in the profile's list, with `icon` when the person's app sent the game's icon (the
  # one shown next to their name in a voice channel): the profile shows it too.
  defp game_json(%UserGame{} = g, user_id) do
    g |> game_json() |> Map.put(:icon, Dissonance.GameArt.icon?(user_id, g.name))
  end

  defp friend_ids(user_id) do
    requested =
      Repo.all(
        from f in Friendship,
          where: f.status == "accepted" and f.requester_id == ^user_id,
          select: f.addressee_id
      )

    received =
      Repo.all(
        from f in Friendship,
          where: f.status == "accepted" and f.addressee_id == ^user_id,
          select: f.requester_id
      )

    requested ++ received
  end

  defp friends_since(a, b) do
    Repo.one(
      from f in Friendship,
        where:
          f.status == "accepted" and
            ((f.requester_id == ^a and f.addressee_id == ^b) or
               (f.requester_id == ^b and f.addressee_id == ^a)),
        select: f.updated_at
    )
  end

  defp mutual_friends(viewer_friends, target_id) do
    common = MapSet.intersection(MapSet.new(viewer_friends), MapSet.new(friend_ids(target_id)))

    if MapSet.size(common) == 0 do
      []
    else
      ids = MapSet.to_list(common)

      Repo.all(
        from u in User,
          where: u.id in ^ids,
          order_by: u.display_name,
          limit: 20,
          select: %{id: u.id, displayName: u.display_name, avatarUrl: u.avatar_url}
      )
    end
  end

  defp mutual_servers(viewer_id, target_id) do
    Repo.all(
      from s in Server,
        join: a in ServerMember,
        on: a.server_id == s.id and a.user_id == ^viewer_id,
        join: b in ServerMember,
        on: b.server_id == s.id and b.user_id == ^target_id,
        # A platform admin inside a server hidden doesn't show up through it (they still see
        # the members' profiles from inside).
        where: not b.hidden,
        order_by: s.name,
        select: %{id: s.id, name: s.name, iconUrl: s.icon_url}
    )
  end
end
