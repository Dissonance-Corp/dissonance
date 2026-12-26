defmodule Dissonance.AppSounds do
  @moduledoc """
  Each person's app sounds, the same on every device: which pack plays and, for each event
  (someone joining the call, a mention, mute…), its own sound, volume and on/off; plus a small
  library of their own sound files, usable for any event.

  The clients own the events, the packs and the built-in sounds (they ship the files and the
  names); the server checks the shape and keeps it tidy:

      %{
        "pack" => "dissonance",          # a pack the clients know
        "volume" => 0.8,                 # every sound, 0..1
        "events" => %{
          "mention" => %{"sound" => "builtin:an-titan", "volume" => 0.6},
          "message" => %{"sound" => "custom:<id of one of the person's sounds>"},
          "sent" => %{"enabled" => false}
        }
      }

  Everything is optional: what is missing plays as the pack has it. A reference to a sound
  of the person's that no longer exists is dropped, both when saved and when read (deleting
  a sound clears it from the events at once).

  Their own sounds are short audio files: MP3, Ogg or WAV, at most 1 MiB each and 32 in all.
  The type is read from the file's first bytes, never from what the client says. The clients
  check the length (a few seconds).

  Every change reaches the person's other devices as `sounds_updated` on `user:<id>`, with
  the same body as `get/1`.
  """

  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Storage
  alias Dissonance.Accounts.User
  alias Dissonance.AppSounds.{Settings, Sound}

  @max_sounds 32
  @max_bytes 1024 * 1024
  @max_events 64
  @id ~r/\A[a-z0-9][a-z0-9_-]{0,63}\z/
  @event ~r/\A[a-zA-Z][a-zA-Z0-9]{0,31}\z/

  def max_sounds, do: @max_sounds
  def max_bytes, do: @max_bytes

  @doc "The person's settings and sounds: `%{settings: map, sounds: [map], limits: map}`."
  def get(%User{id: user_id}) do
    sounds = list_sounds(user_id)

    settings =
      case Repo.get(Settings, user_id) do
        nil -> %{}
        %Settings{settings: s} -> tidy(s, ids_of(sounds))
      end

    view(settings, sounds)
  end

  @doc """
  Replaces the person's settings with `settings` (as sent by a client). A malformed one is
  `{:error, :invalid}`; references to sounds they don't have are dropped. Returns `get/1`.
  """
  def put_settings(%User{id: user_id} = user, settings) do
    with {:ok, parsed} <- parse(settings) do
      sounds = list_sounds(user_id)
      save_settings(user_id, tidy(parsed, ids_of(sounds)))
      broadcast(user)
    end
  end

  @doc """
  Adds a sound of the person's from an upload. `{:ok, sound, view}` or `{:error, reason}`,
  where `reason` is `:limit`, `:too_large`, `:not_audio`, `:invalid_name` or a storage failure.
  """
  def add_sound(%User{id: user_id} = user, %Plug.Upload{} = upload, name) do
    with :ok <- below_limit(user_id),
         :ok <- valid_name(name),
         {:ok, size} <- small_enough(upload),
         {:ok, type} <- audio_type(upload.path),
         {:ok, stored} <- Storage.upload_file(%{upload | content_type: type}) do
      case %Sound{user_id: user_id}
           |> Sound.changeset(%{name: name, url: stored.url, size: size, content_type: type})
           |> Repo.insert() do
        {:ok, sound} ->
          {:ok, view} = broadcast(user)
          {:ok, sound, view}

        {:error, _} ->
          Storage.delete_upload(stored.url)
          {:error, :invalid_name}
      end
    end
  end

  @doc "Renames a sound of the person's. `{:ok, view}`, `{:error, :not_found}` or `{:error, :invalid_name}`."
  def rename_sound(%User{id: user_id} = user, id, name) do
    with %Sound{} = sound <- get_sound(user_id, id),
         {:ok, _} <- sound |> Sound.rename_changeset(%{name: name}) |> Repo.update() do
      broadcast(user)
    else
      nil -> {:error, :not_found}
      {:error, %Ecto.Changeset{}} -> {:error, :invalid_name}
    end
  end

  @doc "Deletes a sound of the person's, its file, and every event that used it. `{:ok, view}` or `{:error, :not_found}`."
  def delete_sound(%User{id: user_id} = user, id) do
    case get_sound(user_id, id) do
      nil ->
        {:error, :not_found}

      sound ->
        Repo.delete!(sound)
        Storage.delete_upload(sound.url)

        case Repo.get(Settings, user_id) do
          nil -> :ok
          %Settings{settings: s} -> save_settings(user_id, tidy(s, ids_of(list_sounds(user_id))))
        end

        broadcast(user)
    end
  end

  def serialize_sound(%Sound{} = s) do
    %{
      id: s.id,
      name: s.name,
      url: s.url,
      size: s.size,
      contentType: s.content_type,
      createdAt: s.inserted_at
    }
  end

  # -- storage -----------------------------------------------------------------

  defp list_sounds(user_id) do
    Repo.all(
      from s in Sound, where: s.user_id == ^user_id, order_by: [asc: s.inserted_at, asc: s.id]
    )
  end

  defp get_sound(user_id, id) do
    case Ecto.UUID.cast(id) do
      {:ok, uuid} -> Repo.get_by(Sound, id: uuid, user_id: user_id)
      :error -> nil
    end
  end

  defp ids_of(sounds), do: MapSet.new(sounds, & &1.id)

  defp save_settings(user_id, settings) do
    now = DateTime.utc_now() |> DateTime.truncate(:second)

    Repo.insert!(%Settings{user_id: user_id, settings: settings, updated_at: now},
      on_conflict: [set: [settings: settings, updated_at: now]],
      conflict_target: :user_id
    )
  end

  defp view(settings, sounds) do
    %{
      settings: settings,
      sounds: Enum.map(sounds, &serialize_sound/1),
      limits: %{maxSounds: @max_sounds, maxBytes: @max_bytes}
    }
  end

  defp broadcast(%User{} = user) do
    view = get(user)
    DissonanceWeb.Endpoint.broadcast("user:#{user.id}", "sounds_updated", view)
    {:ok, view}
  end

  # -- uploads -----------------------------------------------------------------

  defp below_limit(user_id) do
    if Repo.aggregate(from(s in Sound, where: s.user_id == ^user_id), :count) >= @max_sounds,
      do: {:error, :limit},
      else: :ok
  end

  defp valid_name(name) do
    if Sound.rename_changeset(%Sound{}, %{name: name}).valid?,
      do: :ok,
      else: {:error, :invalid_name}
  end

  defp small_enough(%Plug.Upload{path: path}) do
    case File.stat(path) do
      {:ok, %{size: size}} when size > @max_bytes -> {:error, :too_large}
      {:ok, %{size: size}} when size > 0 -> {:ok, size}
      _ -> {:error, :not_audio}
    end
  end

  @doc false
  # The audio type of a file, from its first bytes: MP3 (an ID3 tag or a frame header),
  # Ogg, or RIFF/WAVE. `{:error, :not_audio}` for anything else.
  def audio_type(path) do
    case File.open(path, [:read, :binary], &IO.binread(&1, 12)) do
      {:ok, <<"ID3", _::binary>>} -> {:ok, "audio/mpeg"}
      {:ok, <<0xFF, b, _::binary>>} when Bitwise.band(b, 0xE0) == 0xE0 -> {:ok, "audio/mpeg"}
      {:ok, <<"OggS", _::binary>>} -> {:ok, "audio/ogg"}
      {:ok, <<"RIFF", _::binary-size(4), "WAVE">>} -> {:ok, "audio/wav"}
      _ -> {:error, :not_audio}
    end
  end

  # -- the settings' shape -----------------------------------------------------

  # Checks what a client sent and normalises it: no unknown fields, numbers as floats, empty
  # parts left out.
  defp parse(%{} = s) do
    with true <- Enum.all?(Map.keys(s), &(&1 in ["pack", "volume", "events"])),
         {:ok, pack} <- pack(s["pack"]),
         {:ok, volume} <- volume(s["volume"]),
         {:ok, events} <- events(s["events"]) do
      {:ok, compact(%{"pack" => pack, "volume" => volume, "events" => events})}
    else
      _ -> {:error, :invalid}
    end
  end

  defp parse(_), do: {:error, :invalid}

  defp pack(nil), do: {:ok, nil}
  defp pack(id) when is_binary(id), do: if(Regex.match?(@id, id), do: {:ok, id}, else: :error)
  defp pack(_), do: :error

  defp volume(nil), do: {:ok, nil}
  defp volume(v) when is_number(v) and v >= 0 and v <= 1, do: {:ok, v / 1}
  defp volume(_), do: :error

  defp events(nil), do: {:ok, %{}}

  defp events(%{} = events) when map_size(events) <= @max_events do
    Enum.reduce_while(events, {:ok, %{}}, fn {key, value}, {:ok, acc} ->
      with true <- is_binary(key) and Regex.match?(@event, key),
           {:ok, event} <- event(value) do
        {:cont, {:ok, if(event == %{}, do: acc, else: Map.put(acc, key, event))}}
      else
        _ -> {:halt, :error}
      end
    end)
  end

  defp events(_), do: :error

  defp event(%{} = e) do
    with true <- Enum.all?(Map.keys(e), &(&1 in ["sound", "volume", "enabled"])),
         {:ok, sound} <- sound_ref(e["sound"]),
         {:ok, volume} <- volume(e["volume"]),
         true <- is_nil(e["enabled"]) or is_boolean(e["enabled"]) do
      {:ok, compact(%{"sound" => sound, "volume" => volume, "enabled" => e["enabled"]})}
    else
      _ -> :error
    end
  end

  defp event(_), do: :error

  defp sound_ref(nil), do: {:ok, nil}

  defp sound_ref("builtin:" <> id = ref) do
    if Regex.match?(@id, id), do: {:ok, ref}, else: :error
  end

  defp sound_ref("custom:" <> id) do
    case Ecto.UUID.cast(id) do
      {:ok, uuid} -> {:ok, "custom:" <> uuid}
      :error -> :error
    end
  end

  defp sound_ref(_), do: :error

  defp compact(map), do: map |> Enum.reject(fn {_, v} -> is_nil(v) or v == %{} end) |> Map.new()

  # Drops references to sounds the person doesn't have (any more), and events left empty.
  defp tidy(settings, sound_ids) do
    events =
      for {key, event} <- Map.get(settings, "events", %{}),
          event = drop_missing(event, sound_ids),
          event != %{},
          into: %{},
          do: {key, event}

    compact(Map.put(settings, "events", events))
  end

  defp drop_missing(%{"sound" => "custom:" <> id} = event, sound_ids) do
    if MapSet.member?(sound_ids, id), do: event, else: Map.delete(event, "sound")
  end

  defp drop_missing(event, _), do: event
end
