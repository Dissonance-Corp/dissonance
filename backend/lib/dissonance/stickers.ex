defmodule Dissonance.Stickers do
  @moduledoc """
  Stickers per server, Discord-style: bigger than emoji, sent on their own.

  A message carries one as `<sticker:id>` (the whole message), so a rename
  doesn't break old messages; the image is reachable by id alone
  (`GET /api/stickers/:id`), so anyone who sees the message sees the
  sticker, even outside its server. Members can send the stickers of every
  server they are in, anywhere (other servers, DMs).

  Rules: adding, editing and removing needs "manage emoji & stickers" (the
  emoji permission); up to 30 per server. Members are told when the list
  changes (`stickers_changed` on their user topic) so pickers refresh.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, ServerMember}
  alias Dissonance.Stickers.Sticker

  @max_stickers 30

  def max_stickers, do: @max_stickers

  @doc "How many stickers `server` (or its id) may have: fewer where its plan says so."
  def max_stickers(server), do: Dissonance.Plans.cap(server, :stickers, @max_stickers)

  @doc "The server's stickers, by name."
  def list_server_stickers(server_id) do
    Repo.all(from s in Sticker, where: s.server_id == ^server_id, order_by: [asc: s.name])
  end

  @doc "Every sticker the user can send, with its server's name: servers by name, stickers by name."
  def list_usable(user_id) do
    Repo.all(
      from st in Sticker,
        join: m in ServerMember,
        on: m.server_id == st.server_id and m.user_id == ^user_id,
        join: s in assoc(st, :server),
        order_by: [asc: s.name, asc: st.name],
        select: {st, s.name}
    )
  end

  @doc "A sticker by id (any server), or nil (also for an id that is not a UUID)."
  def get_sticker(id) do
    case Ecto.UUID.cast(id) do
      {:ok, uuid} -> Repo.get(Sticker, uuid)
      :error -> nil
    end
  end

  @doc "A sticker of the server, or nil."
  def get_server_sticker(server_id, id) do
    case get_sticker(id) do
      %Sticker{server_id: ^server_id} = s -> s
      _ -> nil
    end
  end

  def create_sticker(server_id, %ServerMember{} = actor, attrs) do
    cond do
      not Servers.has_permission?(actor, Permissions.manage_emojis()) ->
        {:error, :forbidden}

      Repo.aggregate(from(s in Sticker, where: s.server_id == ^server_id), :count) >=
          max_stickers(server_id) ->
        {:error, :limit}

      true ->
        %Sticker{server_id: server_id, uploaded_by_id: actor.user_id}
        |> Sticker.changeset(attrs)
        |> Repo.insert()
        |> tap(&notify(&1, server_id))
    end
  end

  def update_sticker(%Sticker{} = sticker, %ServerMember{} = actor, attrs) do
    if Servers.has_permission?(actor, Permissions.manage_emojis()) do
      sticker
      |> Sticker.update_changeset(attrs)
      |> Repo.update()
      |> tap(&notify(&1, sticker.server_id))
    else
      {:error, :forbidden}
    end
  end

  @doc "Removes a sticker. Old messages show its placeholder instead."
  def delete_sticker(%Sticker{} = sticker, %ServerMember{} = actor) do
    if Servers.has_permission?(actor, Permissions.manage_emojis()) do
      sticker |> Repo.delete() |> tap(&notify(&1, sticker.server_id))
    else
      {:error, :forbidden}
    end
  end

  @doc "How a message writes this sticker."
  def token(%Sticker{id: id}), do: "<sticker:#{id}>"

  def serialize(%Sticker{} = s, server_name \\ nil) do
    base = %{
      id: s.id,
      name: s.name,
      description: s.description,
      emoji: s.emoji,
      url: s.url,
      animated: s.animated,
      serverId: s.server_id,
      token: token(s)
    }

    if server_name, do: Map.put(base, :serverName, server_name), else: base
  end

  # Tells the server's members their usable stickers changed.
  defp notify({:ok, _}, server_id) do
    member_ids =
      Repo.all(from m in ServerMember, where: m.server_id == ^server_id, select: m.user_id)

    Enum.each(member_ids, fn id ->
      DissonanceWeb.Endpoint.broadcast("user:#{id}", "stickers_changed", %{serverId: server_id})
    end)
  end

  defp notify(_, _), do: :ok
end
