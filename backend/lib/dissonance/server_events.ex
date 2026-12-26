defmodule Dissonance.ServerEvents do
  @moduledoc """
  Tells a server's members that its structure changed (channels, categories, roles,
  who holds which role, who joined), so their apps refresh without a reload.

  The event is `server_changed` on each member's `user:<id>` topic, with
  `%{serverId: id}`. It carries no data on purpose: the client refetches what it shows,
  and the server re-checks permissions on that fetch, so nobody learns more than the API
  already lets them read.
  """

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Repo
  alias Dissonance.Servers.ServerMember

  @doc "Notifies every member of `server_id`. Always returns `:ok`."
  def server_changed(server_id) do
    member_ids = Repo.all(from m in ServerMember, where: m.server_id == ^server_id, select: m.user_id)

    Enum.each(member_ids, fn id ->
      DissonanceWeb.Endpoint.broadcast("user:#{id}", "server_changed", %{serverId: server_id})
    end)
  end

  @doc "Notifies a specific user that their permissions in `server_id` changed."
  def permissions_updated(server_id, user_id, permissions) do
    DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "permissions_updated", %{
      serverId: server_id,
      permissions: permissions,
      timestamp: System.system_time(:millisecond)
    })
  end

  @doc "Notifies all members of `server_id` that permissions may have changed."
  def notify_server_permissions_changed(server_id) do
    members = Repo.all(from sm in ServerMember, where: sm.server_id == ^server_id)
    Enum.each(members, fn member ->
      perms = Dissonance.Servers.member_permissions(member)
      permissions_updated(server_id, member.user_id, perms)
    end)
  end

  @doc "PubSub topic every open text channel of `server_id` listens to (ChannelChannel)."
  def members_topic(server_id), do: "server_members:#{server_id}"

  @doc """
  `user_id` is no longer in `server_id` (`reason`: "kicked", "banned" or "left"):

    * their open text channels of that server close at once (they were authorized at join);
    * they are taken out of the server's calls (asked of LiveKit, not of presence);
    * they stop following the server's threads (`Dissonance.Threads.forget_member/2`);
    * their apps get `server_removed` on `user:<id>`, with `%{serverId, serverName, reason}`
      (the apps leave the server's screens and, unless they left themselves, say why);
    * everyone else's member list refreshes (`server_changed`).
  """
  def member_removed(server_id, user_id, reason) do
    Phoenix.PubSub.broadcast(Dissonance.PubSub, members_topic(server_id), {:member_removed, to_string(user_id)})
    notify_removed(user_id, server_id, server_name(server_id), reason)
    Dissonance.Voice.remove_from_server_calls(server_id, user_id)
    Dissonance.Threads.forget_member(server_id, user_id)
    Dissonance.PresenceVisibility.server_changed(server_id, [user_id])
    server_changed(server_id)
  end

  @doc """
  `server` was deleted: each of `member_ids` gets `server_removed` with reason "deleted"
  (sent after the delete, so the name comes from the struct, not the database).
  """
  def server_deleted(server, member_ids) do
    Enum.each(member_ids, &notify_removed(&1, server.id, server.name, "deleted"))
  end

  defp notify_removed(user_id, server_id, server_name, reason) do
    DissonanceWeb.Endpoint.broadcast("user:#{user_id}", "server_removed", %{
      serverId: server_id,
      serverName: server_name,
      reason: reason
    })
  end

  defp server_name(server_id) do
    Repo.one(from s in Dissonance.Servers.Server, where: s.id == ^server_id, select: s.name)
  end

  @doc "Notifies after a successful change; any other result passes through untouched."
  def after_change({:ok, _} = result, server_id) do
    server_changed(server_id)
    result
  end

  def after_change(other, _server_id), do: other
end
