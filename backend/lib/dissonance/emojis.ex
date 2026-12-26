defmodule Dissonance.Emojis do
  @moduledoc """
  Custom emoji per server, Discord-style.

  Messages carry them as `<:name:id>` (`<a:name:id>` when animated), so a
  rename doesn't break old messages; the image is reachable by id alone
  (`GET /api/emojis/:id`), so anyone can see one, even outside its server. Members
  can use the emoji of every server they are in, anywhere (other servers,
  DMs), also as reactions.

  Rules: adding, renaming and removing needs "manage emoji"; up to 50 per
  server. Members are told when the list changes (`emojis_changed` on their
  user topic) so pickers refresh.
  """

  import Ecto.Query, warn: false

  alias Dissonance.Emojis.Emoji
  alias Dissonance.Repo
  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, ServerMember}

  @max_emojis 50

  def max_emojis, do: @max_emojis

  @doc "How many emoji `server` (or its id) may have: fewer where its plan says so."
  def max_emojis(server), do: Dissonance.Plans.cap(server, :emojis, @max_emojis)

  @doc "The server's emoji, by name."
  def list_server_emojis(server_id) do
    Repo.all(from e in Emoji, where: e.server_id == ^server_id, order_by: [asc: e.name])
  end

  @doc """
  Every emoji the user can use: those of each server they are a member of,
  with the server's id and name, servers by name, emoji by name.
  """
  def list_usable(user_id) do
    Repo.all(
      from e in Emoji,
        join: m in ServerMember,
        on: m.server_id == e.server_id and m.user_id == ^user_id,
        join: s in assoc(e, :server),
        order_by: [asc: s.name, asc: e.name],
        select: {e, s.name}
    )
  end

  @doc "An emoji by id (any server), or nil (also for an id that is not a UUID)."
  def get_emoji(id) do
    case Ecto.UUID.cast(id) do
      {:ok, uuid} -> Repo.get(Emoji, uuid)
      :error -> nil
    end
  end

  @doc "An emoji of the server, or nil."
  def get_server_emoji(server_id, id) do
    case get_emoji(id) do
      %Emoji{server_id: ^server_id} = e -> e
      _ -> nil
    end
  end

  @doc "Adds an emoji to the server; `actor` (the membership) needs \"manage emoji\"."
  def create_emoji(server_id, %ServerMember{} = actor, attrs) do
    cond do
      not Servers.has_permission?(actor, Permissions.manage_emojis()) ->
        {:error, :forbidden}

      Repo.aggregate(from(e in Emoji, where: e.server_id == ^server_id), :count) >= max_emojis(server_id) ->
        {:error, :limit}

      true ->
        %Emoji{server_id: server_id, uploaded_by_id: actor.user_id}
        |> Emoji.changeset(attrs)
        |> Repo.insert()
        |> tap(&notify(&1, server_id))
    end
  end

  @doc "Renames an emoji; needs \"manage emoji\"."
  def rename_emoji(%Emoji{} = emoji, %ServerMember{} = actor, attrs) do
    if Servers.has_permission?(actor, Permissions.manage_emojis()) do
      emoji |> Emoji.rename_changeset(attrs) |> Repo.update() |> tap(&notify(&1, emoji.server_id))
    else
      {:error, :forbidden}
    end
  end

  @doc "Deletes an emoji; needs \"manage emoji\". Old messages show `:name:` instead."
  def delete_emoji(%Emoji{} = emoji, %ServerMember{} = actor) do
    if Servers.has_permission?(actor, Permissions.manage_emojis()) do
      emoji |> Repo.delete() |> tap(&notify(&1, emoji.server_id))
    else
      {:error, :forbidden}
    end
  end

  @doc "How a message writes this emoji."
  def token(%Emoji{} = e), do: "<#{if e.animated, do: "a", else: ""}:#{e.name}:#{e.id}>"

  def serialize(%Emoji{} = e, server_name \\ nil) do
    base = %{
      id: e.id,
      name: e.name,
      url: e.url,
      animated: e.animated,
      serverId: e.server_id,
      token: token(e)
    }

    if server_name, do: Map.put(base, :serverName, server_name), else: base
  end

  # Tells the server's members their usable emoji changed.
  defp notify({:ok, _}, server_id) do
    member_ids = Repo.all(from m in ServerMember, where: m.server_id == ^server_id, select: m.user_id)

    Enum.each(member_ids, fn id ->
      DissonanceWeb.Endpoint.broadcast("user:#{id}", "emojis_changed", %{serverId: server_id})
    end)
  end

  defp notify(_, _), do: :ok
end
