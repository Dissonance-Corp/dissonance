defmodule DissonanceWeb.AdminLogTest do
  @moduledoc """
  What admins do is recorded: who, what, on whom, from which IP.

  The `admin_logs` table existed since the start, but nothing wrote to it.
  """
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{AdminLog, User}

  defp user(attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(Map.merge(%{email: "l_#{n}@example.com", google_sub: "l_sub_#{n}", display_name: "U#{n}"}, attrs))
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp admin, do: user(%{role: "admin"})

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp entries(admin), do: Repo.all(from l in AdminLog, where: l.actor_id == ^admin.id, order_by: l.inserted_at)

  setup do
    %{admin: admin()}
  end

  test "changing a role and revoking access are recorded with the target and the IP", %{conn: conn, admin: admin} do
    target = user() |> Dissonance.TeamFixtures.two_factor_on()
    conn |> as(admin) |> put(~p"/api/admin/users/#{target.id}/role", %{role: "staff"}) |> json_response(200)
    conn |> as(admin) |> delete(~p"/api/admin/users/#{target.id}/access") |> response(204)

    assert [role, revoke] = entries(admin)
    assert %{action: "user.role", target_type: "user", target_id: id, metadata: %{"from" => "member", "to" => "staff", "ip" => "127.0.0.1"}} = role
    assert id == target.id
    assert %{action: "user.revoke_access", target_id: ^id} = revoke
  end

  test "the e-mail list and sign-up invites are recorded", %{conn: conn, admin: admin} do
    conn |> as(admin) |> post(~p"/api/admin/allowed-emails", %{email: "Nova@Example.com"}) |> json_response(201)
    conn |> as(admin) |> delete(~p"/api/admin/allowed-emails/nova@example.com") |> response(204)

    %{"data" => %{"id" => invite_id}} =
      conn |> as(admin) |> post(~p"/api/admin/account-invites", %{max_uses: 2, note: "amigos"}) |> json_response(201)

    conn |> as(admin) |> delete(~p"/api/admin/account-invites/#{invite_id}") |> response(204)

    assert [
             %{action: "allowlist.add", metadata: %{"email" => "nova@example.com"}},
             %{action: "allowlist.remove", metadata: %{"email" => "nova@example.com"}},
             %{action: "account_invite.create", target_id: ^invite_id, metadata: %{"max_uses" => 2, "note" => "amigos"}},
             %{action: "account_invite.delete", target_id: ^invite_id}
           ] = entries(admin)
  end

  test "a refused action records nothing", %{conn: conn, admin: admin} do
    conn |> as(admin) |> post(~p"/api/admin/users/#{Ecto.UUID.generate()}/promote") |> json_response(404)
    conn |> as(admin) |> post(~p"/api/admin/allowed-emails", %{email: "nope"}) |> json_response(422)
    assert entries(admin) == []
  end

  test "only admins read the log, newest first", %{conn: conn, admin: admin} do
    conn |> as(admin) |> post(~p"/api/admin/allowed-emails", %{email: "a@example.com"}) |> json_response(201)
    conn |> as(admin) |> post(~p"/api/admin/allowed-emails", %{email: "b@example.com"}) |> json_response(201)

    assert conn |> as(user()) |> get(~p"/api/admin/logs") |> json_response(403)

    data = conn |> as(admin) |> get(~p"/api/admin/logs") |> json_response(200) |> Map.get("data")
    mine = Enum.filter(data, &(&1["actor"]["id"] == admin.id))
    assert [%{"metadata" => %{"email" => "b@example.com"}}, %{"metadata" => %{"email" => "a@example.com"}}] = mine
  end

  test "deleting an admin keeps their entries, without the author", %{conn: conn, admin: admin} do
    conn |> as(admin) |> post(~p"/api/admin/allowed-emails", %{email: "c@example.com"}) |> json_response(201)
    [entry] = entries(admin)

    Repo.delete!(admin)
    assert %AdminLog{actor_id: nil, action: "allowlist.add"} = Repo.get!(AdminLog, entry.id)
  end
end
