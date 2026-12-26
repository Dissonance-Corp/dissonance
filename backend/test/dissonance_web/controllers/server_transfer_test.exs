defmodule DissonanceWeb.ServerTransferTest do
  @moduledoc """
  Passing a server to another member (R6): the owner does it, or a platform admin (logged).
  Only `owner_id` changes; the old owner can leave afterwards.
  """
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query, only: [from: 2]

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.{AdminLog, User}

  defp user(name, role \\ "member") do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name, role: role})
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp transfer(conn, actor, server, to), do: conn |> as(actor) |> post(~p"/api/servers/#{server.id}/transfer", %{user_id: to})

  setup %{conn: conn} do
    owner = user("dono")
    member = user("membro")
    outsider = user("fora")

    %{"data" => %{"id" => id}} = conn |> as(owner) |> post(~p"/api/servers", %{name: "Casa"}) |> json_response(201)
    server = Servers.get_server(id)
    {:ok, _} = Servers.add_member(server, member)

    %{owner: owner, member: member, outsider: outsider, server: server}
  end

  test "the owner passes the server to a member and can then leave", %{conn: conn, owner: owner, member: member, server: server} do
    assert %{"data" => %{"ownerId" => new_owner}} = conn |> transfer(owner, server, member.id) |> json_response(200)
    assert new_owner == member.id
    assert Servers.get_server(server.id).owner_id == member.id

    # The old owner is a plain member now: no more transfers, and leaving works.
    assert conn |> transfer(owner, server, owner.id) |> json_response(403)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/members/me") |> response(204)
  end

  test "only the owner transfers", %{conn: conn, owner: owner, member: member, outsider: outsider, server: server} do
    assert %{"error" => "only the owner can transfer the server"} = conn |> transfer(member, server, member.id) |> json_response(403)
    assert conn |> transfer(outsider, server, outsider.id) |> json_response(403)
    assert Servers.get_server(server.id).owner_id == owner.id
  end

  test "the new owner must be a member, not suspended, and not already the owner", %{conn: conn, owner: owner, member: member, outsider: outsider, server: server} do
    assert %{"error" => "new owner is not a member"} = conn |> transfer(owner, server, outsider.id) |> json_response(422)
    assert %{"error" => "new owner is not a member"} = conn |> transfer(owner, server, "not-a-uuid") |> json_response(422)
    assert %{"error" => "new owner is not a member"} = conn |> transfer(owner, server, Ecto.UUID.generate()) |> json_response(422)
    assert %{"error" => "already the owner"} = conn |> transfer(owner, server, owner.id) |> json_response(422)

    member |> Ecto.Changeset.change(suspended_at: DateTime.utc_now() |> DateTime.truncate(:second)) |> Repo.update!()
    assert %{"error" => "new owner is suspended"} = conn |> transfer(owner, server, member.id) |> json_response(422)

    assert Servers.get_server(server.id).owner_id == owner.id
  end

  test "a guest from another instance can't receive the server", %{conn: conn, owner: owner, server: server} do
    guest =
      user("convidado")
      |> Ecto.Changeset.change(home_domain: "b.example", home_user_id: Ecto.UUID.generate(), username: "convidado@b.example")
      |> Repo.update!()

    {:ok, _} = Servers.add_member(server, guest)
    assert %{"error" => "new owner is a guest"} = conn |> transfer(owner, server, guest.id) |> json_response(422)
    assert Servers.get_server(server.id).owner_id == owner.id
  end

  test "a platform admin inside hidden can transfer, and it goes to the admin log", %{conn: conn, member: member, server: server} do
    admin = user("equipe", "admin")
    {:ok, _} = Servers.enter_hidden(server, admin)

    # Not to themselves: they are inside hidden, not a member anyone sees.
    assert %{"error" => "new owner is not a member"} = conn |> transfer(admin, server, admin.id) |> json_response(422)

    assert conn |> transfer(admin, server, member.id) |> json_response(200)
    assert Servers.get_server(server.id).owner_id == member.id

    assert [%AdminLog{action: "server.transfer", target_id: target}] =
             Repo.all(from l in AdminLog, where: l.actor_id == ^admin.id and l.action == "server.transfer")

    assert target == server.id
  end

  test "the owner's own transfer is not logged as a team action", %{conn: conn, owner: owner, member: member, server: server} do
    conn |> transfer(owner, server, member.id) |> json_response(200)
    refute Repo.exists?(from l in AdminLog, where: l.action == "server.transfer")
  end
end
