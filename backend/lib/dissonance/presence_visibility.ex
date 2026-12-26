defmodule Dissonance.PresenceVisibility do
  @moduledoc """
  Whose presence a user may see: the same rule as profiles (`Dissonance.Profiles`). That
  means themselves, their friends, and anyone who shares a server with them.

  Presence (`presence:global`) is a single topic, so the filter is in `PresenceChannel`. It
  keeps each viewer's set and drops everyone else from `presence_state` and every
  `presence_diff`. That covers status, the call someone is in, and the game they're
  playing. When the set may have changed (a friendship accepted or undone, someone joins,
  leaves or is removed from a server, a server is deleted), `changed/1` tells the
  affected users' connections to recompute it.
  """

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Repo
  alias Dissonance.Friendships.Friendship
  alias Dissonance.Servers.ServerMember

  @doc "The ids (strings) whose presence `user_id` may see, themselves included."
  def visible_ids(user_id) do
    friends =
      Repo.all(
        from f in Friendship,
          where: f.status == "accepted" and (f.requester_id == ^user_id or f.addressee_id == ^user_id),
          select: [f.requester_id, f.addressee_id]
      )
      |> List.flatten()

    co_members =
      Repo.all(
        from m in ServerMember,
          join: mine in ServerMember,
          on: mine.server_id == m.server_id and mine.user_id == ^user_id,
          # A platform admin inside hidden sees the others; the others don't see them.
          where: not m.hidden,
          distinct: true,
          select: m.user_id
      )

    MapSet.new([user_id | friends ++ co_members], &to_string/1)
  end

  @doc "True when `viewer_id` may see `target_id`'s presence."
  def visible?(viewer_id, target_id) do
    to_string(viewer_id) == to_string(target_id) or
      MapSet.member?(visible_ids(viewer_id), to_string(target_id))
  end

  @doc "Subscribes the caller to changes of `user_id`'s set."
  def subscribe(user_id), do: Phoenix.PubSub.subscribe(Dissonance.PubSub, topic(user_id))

  @doc "Tells these users' connections that whom they may see may have changed."
  def changed(user_ids) do
    user_ids
    |> Enum.uniq()
    |> Enum.each(&Phoenix.PubSub.broadcast(Dissonance.PubSub, topic(&1), :presence_visibility_changed))
  end

  @doc "Every member of `server_id` (plus `extra` ids) may now see a different set."
  def server_changed(server_id, extra \\ []) do
    members = Repo.all(from m in ServerMember, where: m.server_id == ^server_id, select: m.user_id)
    changed(members ++ extra)
  end

  defp topic(user_id), do: "presence_visibility:#{user_id}"
end
