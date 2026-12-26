defmodule Dissonance.Rail do
  @moduledoc """
  Each person's server rail: the order of their servers and folders of servers,
  the same on every device.

  The layout is a list, top to bottom, of
    * `%{"server" => server_id}`, or
    * `%{"folder" => folder_id, "name" => name | nil, "color" => 0..7 | nil, "servers" => [server_id]}`.

  What is stored is always tidy (`put/2`), and what is read is merged with the person's
  current servers (`get/1`):
    * servers they are not in, repeats and empty folders are dropped, and a folder left with a
      single server becomes that server;
    * servers missing from it (just joined) go at the top, newest first;
    * with nothing saved, the rail is their servers by name (as before this existed).

  Every change reaches the person's other devices as `rail_updated` on `user:<id>`.
  """

  import Ecto.Query

  alias Dissonance.Repo
  alias Dissonance.Accounts.User
  alias Dissonance.Rail.Layout
  alias Dissonance.Servers.{Server, ServerMember}

  @max_items 500
  @max_name 32
  @max_folder_id 64
  # Folder colors are picked from a fixed palette (the clients hold the colors).
  @palette 0..7

  @doc "The person's rail, merged with the servers they are in now."
  def get(%User{id: user_id}) do
    servers = member_servers(user_id)

    case Repo.get(Layout, user_id) do
      # The same order as `GET /api/servers` (by name, in the database's collation).
      nil -> Enum.map(servers, &%{"server" => &1.id})
      %Layout{items: items} -> merge(items, servers)
    end
  end

  @doc """
  Replaces the person's rail with `items` (as sent by a client). Malformed entries make it
  `{:error, :invalid}`; servers they are not in are simply left out. Returns the merged rail.
  """
  def put(%User{id: user_id} = user, items) when is_list(items) and length(items) <= @max_items do
    with {:ok, parsed} <- parse(items) do
      servers = member_servers(user_id)
      tidy = tidy(parsed, MapSet.new(servers, & &1.id))
      now = DateTime.utc_now() |> DateTime.truncate(:second)

      Repo.insert!(%Layout{user_id: user_id, items: tidy, updated_at: now},
        on_conflict: [set: [items: tidy, updated_at: now]],
        conflict_target: :user_id
      )

      merged = merge(tidy, servers)
      DissonanceWeb.Endpoint.broadcast("user:#{user.id}", "rail_updated", %{items: merged})
      {:ok, merged}
    end
  end

  def put(_user, _items), do: {:error, :invalid}

  # The servers the person is in, with when they joined (the newest go first when missing).
  defp member_servers(user_id) do
    Repo.all(
      from s in Server,
        join: m in ServerMember,
        on: m.server_id == s.id and m.user_id == ^user_id,
        order_by: s.name,
        select: %{id: s.id, name: s.name, joined_at: m.joined_at}
    )
  end

  # Stored items, tidied against the current servers, with the missing ones on top.
  defp merge(items, servers) do
    known = MapSet.new(servers, & &1.id)
    tidy = tidy(items, known)
    placed = tidy |> Enum.flat_map(&ids_of/1) |> MapSet.new()

    missing =
      servers
      |> Enum.reject(&MapSet.member?(placed, &1.id))
      |> Enum.sort_by(& &1.joined_at, {:desc, DateTime})
      |> Enum.map(&%{"server" => &1.id})

    missing ++ tidy
  end

  defp ids_of(%{"server" => id}), do: [id]
  defp ids_of(%{"servers" => ids}), do: ids

  # Drops unknown servers and repeats (first place wins), then empty folders; a folder of one
  # becomes that server.
  defp tidy(items, known) do
    {out, _seen} =
      Enum.reduce(items, {[], MapSet.new()}, fn item, {acc, seen} ->
        case item do
          %{"server" => id} ->
            if MapSet.member?(known, id) and not MapSet.member?(seen, id),
              do: {[%{"server" => id} | acc], MapSet.put(seen, id)},
              else: {acc, seen}

          %{"folder" => _, "servers" => ids} = folder ->
            kept =
              ids
              |> Enum.filter(&MapSet.member?(known, &1))
              |> Enum.reject(&MapSet.member?(seen, &1))
              |> Enum.uniq()

            seen = Enum.reduce(kept, seen, &MapSet.put(&2, &1))

            case kept do
              [] -> {acc, seen}
              [one] -> {[%{"server" => one} | acc], seen}
              _ -> {[folder_item(folder, kept) | acc], seen}
            end

          _ ->
            {acc, seen}
        end
      end)

    Enum.reverse(out)
  end

  defp folder_item(folder, ids) do
    %{
      "folder" => folder["folder"],
      "name" => folder["name"],
      "color" => folder["color"],
      "servers" => ids
    }
  end

  # Checks the shape of what a client sent and normalises it (names trimmed, ids made).
  defp parse(items) do
    items
    |> Enum.reduce_while({:ok, []}, fn item, {:ok, acc} ->
      case parse_item(item) do
        {:ok, parsed} -> {:cont, {:ok, [parsed | acc]}}
        :error -> {:halt, {:error, :invalid}}
      end
    end)
    |> case do
      {:ok, parsed} -> unique_folder_ids(Enum.reverse(parsed))
      error -> error
    end
  end

  defp parse_item(%{"server" => id} = item) when map_size(item) == 1 do
    case Ecto.UUID.cast(id) do
      {:ok, id} -> {:ok, %{"server" => id}}
      :error -> :error
    end
  end

  defp parse_item(%{"servers" => ids} = folder) when is_list(ids) and length(ids) <= @max_items do
    with {:ok, ids} <- cast_ids(ids),
         {:ok, folder_id} <- folder_id(folder["folder"]),
         {:ok, name} <- folder_name(folder["name"]),
         {:ok, color} <- folder_color(folder["color"]) do
      {:ok, %{"folder" => folder_id, "name" => name, "color" => color, "servers" => ids}}
    else
      _ -> :error
    end
  end

  defp parse_item(_), do: :error

  defp cast_ids(ids) do
    Enum.reduce_while(ids, {:ok, []}, fn id, {:ok, acc} ->
      case Ecto.UUID.cast(id) do
        {:ok, id} -> {:cont, {:ok, [id | acc]}}
        :error -> {:halt, :error}
      end
    end)
    |> case do
      {:ok, ids} -> {:ok, Enum.reverse(ids)}
      :error -> :error
    end
  end

  # A client makes the id of a new folder; one without gets one here.
  defp folder_id(nil), do: {:ok, Ecto.UUID.generate()}
  defp folder_id(id) when is_binary(id) and byte_size(id) in 1..@max_folder_id, do: {:ok, id}
  defp folder_id(_), do: :error

  defp folder_name(nil), do: {:ok, nil}

  defp folder_name(name) when is_binary(name) do
    case String.trim(name) do
      "" -> {:ok, nil}
      trimmed -> if String.length(trimmed) <= @max_name, do: {:ok, trimmed}, else: :error
    end
  end

  defp folder_name(_), do: :error

  defp folder_color(nil), do: {:ok, nil}
  defp folder_color(c) when is_integer(c) and c in @palette, do: {:ok, c}
  defp folder_color(_), do: :error

  # Two folders sent with the same id: the second gets a new one.
  defp unique_folder_ids(items) do
    {items, _} =
      Enum.map_reduce(items, MapSet.new(), fn
        %{"folder" => id} = folder, seen ->
          id = if MapSet.member?(seen, id), do: Ecto.UUID.generate(), else: id
          {%{folder | "folder" => id}, MapSet.put(seen, id)}

        item, seen ->
          {item, seen}
      end)

    {:ok, items}
  end
end
