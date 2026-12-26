defmodule Dissonance.Soundboard do
  @moduledoc """
  Server soundboards: short sounds anyone in a voice call can play to everyone
  there. Playing is broadcast by the clients over LiveKit; the server stores the
  sounds, checks permissions and counts plays.

  Rules: adding and removing sounds needs "manage sounds" (up to 100 per server);
  playing needs "speak".
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, ServerMember}
  alias Dissonance.Soundboard.{Sound, SoundPlay}

  @max_sounds 100

  def max_sounds, do: @max_sounds

  @doc "How many sounds `server` (or its id) may have: fewer where its plan says so."
  def max_sounds(server), do: Dissonance.Plans.cap(server, :sounds, @max_sounds)

  @doc """
  The server's sounds, oldest first, as `{sound, total_plays, my_plays, my_last_play}`.
  """
  def list_sounds(server_id, user_id) do
    totals =
      from p in SoundPlay,
        group_by: p.sound_id,
        select: %{sound_id: p.sound_id, count: count(p.id)}

    mine =
      from p in SoundPlay,
        where: p.user_id == ^user_id,
        group_by: p.sound_id,
        select: %{sound_id: p.sound_id, count: count(p.id), last: max(p.inserted_at)}

    Repo.all(
      from s in Sound,
        left_join: t in subquery(totals),
        on: t.sound_id == s.id,
        left_join: m in subquery(mine),
        on: m.sound_id == s.id,
        where: s.server_id == ^server_id,
        order_by: [asc: s.inserted_at],
        select: {s, coalesce(t.count, 0), coalesce(m.count, 0), m.last}
    )
  end

  @doc "A sound of the server, or nil (also for an id that is not a UUID)."
  def get_sound(server_id, id) do
    case Ecto.UUID.cast(id) do
      {:ok, uuid} -> Repo.get_by(Sound, id: uuid, server_id: server_id)
      :error -> nil
    end
  end

  @doc "Adds a sound to the server. `actor` is the membership adding it; needs \"manage sounds\"."
  def create_sound(server_id, %ServerMember{} = actor, attrs) do
    cond do
      not Servers.has_permission?(actor, Permissions.manage_sounds()) ->
        {:error, :forbidden}

      Repo.aggregate(from(s in Sound, where: s.server_id == ^server_id), :count) >= max_sounds(server_id) ->
        {:error, :limit}

      true ->
        %Sound{server_id: server_id, uploaded_by_id: actor.user_id}
        |> Sound.changeset(attrs)
        |> Repo.insert()
    end
  end

  @doc "Changes a sound's name, emoji or volume; needs \"manage sounds\"."
  def update_sound(%Sound{} = sound, %ServerMember{} = actor, attrs) do
    if Servers.has_permission?(actor, Permissions.manage_sounds()) do
      sound |> Sound.update_changeset(attrs) |> Repo.update()
    else
      {:error, :forbidden}
    end
  end

  @doc "A sound's play counts, as `{plays, my_plays, my_last}`."
  def play_stats(%Sound{} = sound, user_id) do
    plays = Repo.aggregate(from(p in SoundPlay, where: p.sound_id == ^sound.id), :count)

    Repo.one(
      from p in SoundPlay,
        where: p.sound_id == ^sound.id and p.user_id == ^user_id,
        select: {count(p.id), max(p.inserted_at)}
    )
    |> then(fn {my, last} -> {plays, my, last} end)
  end

  @doc "Deletes a sound; needs \"manage sounds\"."
  def delete_sound(%Sound{} = sound, %ServerMember{} = actor) do
    if Servers.has_permission?(actor, Permissions.manage_sounds()) do
      Repo.delete(sound)
    else
      {:error, :forbidden}
    end
  end

  @doc "Records a play. Needs the \"speak\" permission, like talking in the call."
  def record_play(%Sound{} = sound, %ServerMember{} = actor) do
    if Servers.has_permission?(actor, Permissions.speak_voice()) do
      Repo.insert(%SoundPlay{sound_id: sound.id, user_id: actor.user_id})
    else
      {:error, :forbidden}
    end
  end
end
