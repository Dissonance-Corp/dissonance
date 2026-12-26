defmodule Dissonance.ServerEventsTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.{Channels, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Servers.Role

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "events_#{n}@example.com", google_sub: "events_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp listen(user), do: DissonanceWeb.Endpoint.subscribe("user:#{user.id}")

  # Creating the server already sends events; they are drained before each test.
  setup do
    owner = insert_user("Dono")
    member = insert_user("Membro")
    outsider = insert_user("De fora")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, _} = Servers.add_member(server, member)
    owner_membership = Servers.get_membership(server, owner)

    Enum.each([owner, member, outsider], &listen/1)
    flush()

    %{server: server, owner: owner, member: member, outsider: outsider, actor: owner_membership}
  end

  defp flush do
    receive do
      %Phoenix.Socket.Broadcast{} -> flush()
    after
      0 -> :ok
    end
  end

  defp assert_changed(user, server) do
    topic = "user:#{user.id}"
    server_id = server.id
    assert_receive %Phoenix.Socket.Broadcast{topic: ^topic, event: "server_changed", payload: %{serverId: ^server_id}}
  end

  test "creating a voice channel tells every member, and nobody outside the server", ctx do
    {:ok, _} = Channels.create_channel(ctx.server, %{name: "papo", type: "voice"})

    assert_changed(ctx.owner, ctx.server)
    assert_changed(ctx.member, ctx.server)

    outsider_topic = "user:#{ctx.outsider.id}"
    refute_receive %Phoenix.Socket.Broadcast{topic: ^outsider_topic}
  end

  test "renaming and deleting a channel tell the members", ctx do
    {:ok, channel} = Channels.create_channel(ctx.server, %{name: "papo", type: "voice"})
    flush()

    {:ok, channel} = Channels.update_channel(channel, %{"name" => "conversa"})
    assert_changed(ctx.member, ctx.server)
    flush()

    {:ok, _} = Channels.delete_channel(channel)
    assert_changed(ctx.member, ctx.server)
  end

  test "creating a category tells the members", ctx do
    {:ok, _} = Channels.create_category(ctx.server, %{name: "Jogos", position: 5})
    assert_changed(ctx.member, ctx.server)
  end

  test "a failed change tells nobody", ctx do
    {:error, _} = Channels.create_channel(ctx.server, %{name: "", type: "voice"})
    member_topic = "user:#{ctx.member.id}"
    refute_receive %Phoenix.Socket.Broadcast{topic: ^member_topic}
  end

  test "creating, editing and deleting a role tell the members", ctx do
    {:ok, role} = Servers.create_role(ctx.server, ctx.actor, %{"name" => "Musico"})
    assert_changed(ctx.member, ctx.server)
    flush()

    {:ok, role} = Servers.update_role(role, ctx.actor, %{"permissions" => 0})
    assert_changed(ctx.member, ctx.server)
    flush()

    {:ok, _} = Servers.delete_role(role, ctx.actor)
    assert_changed(ctx.member, ctx.server)
  end

  test "editing @everyone (the default role) tells the members", ctx do
    everyone = Repo.get_by!(Role, server_id: ctx.server.id, is_default: true)
    {:ok, _} = Servers.update_role(everyone, ctx.actor, %{"permissions" => 0})
    assert_changed(ctx.member, ctx.server)
  end

  test "giving and taking a role from a member tell the members", ctx do
    {:ok, role} = Servers.create_role(ctx.server, ctx.actor, %{"name" => "Musico"})
    flush()
    member = Servers.get_membership(ctx.server, ctx.member)

    {:ok, _} = Servers.add_member_role(member, role, ctx.actor)
    assert_changed(ctx.member, ctx.server)
    flush()

    {:ok, _} = Servers.remove_member_role(member, role, ctx.actor)
    assert_changed(ctx.member, ctx.server)
  end

  test "someone joining through an invite tells the members, the new one included", ctx do
    {:ok, invite} = Servers.create_invite(ctx.server, ctx.owner)
    flush()

    {:ok, _} = Servers.consume_invite(invite.code, ctx.outsider)

    assert_changed(ctx.owner, ctx.server)
    assert_changed(ctx.member, ctx.server)
    assert_changed(ctx.outsider, ctx.server)
  end

  test "an invite that lets nobody in tells nobody", ctx do
    {:ok, invite} = Servers.create_invite(ctx.server, ctx.owner)
    flush()

    assert {:error, :already_member} = Servers.consume_invite(invite.code, ctx.member)

    owner_topic = "user:#{ctx.owner.id}"
    refute_receive %Phoenix.Socket.Broadcast{topic: ^owner_topic}
  end

  test "reordering roles tells the members", ctx do
    {:ok, a} = Servers.create_role(ctx.server, ctx.actor, %{"name" => "A"})
    {:ok, b} = Servers.create_role(ctx.server, ctx.actor, %{"name" => "B"})
    flush()

    others =
      ctx.server
      |> Servers.list_roles()
      |> Enum.reject(&(&1.is_default or &1.id in [a.id, b.id]))
      |> Enum.map(& &1.id)

    {:ok, _} = Servers.reorder_roles(ctx.server, ctx.actor, [b.id, a.id] ++ others)
    assert_changed(ctx.member, ctx.server)
  end
end
