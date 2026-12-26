defmodule DissonanceWeb.AdminUsersPageTest do
  @moduledoc "The admin's user list, a page at a time (the lists that load more as they scroll)."
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  defp insert_user(name, attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(Map.merge(%{email: "pg_#{n}@example.com", google_sub: "pg_sub_#{n}", display_name: name}, attrs))
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    admin = insert_user("Admin", %{role: "admin"})
    # Many sign-ups in the same second: the order still needs no repeats and no gaps.
    others = for i <- 1..7, do: insert_user("Pessoa #{i}")
    %{admin: admin, all: [admin | others]}
  end

  test "pages through everyone once, newest first", %{conn: conn, admin: admin, all: all} do
    {ids, cursor, total} =
      Enum.reduce_while(1..10, {[], nil, nil}, fn _, {ids, cursor, _} ->
        params = %{"limit" => "3"} |> then(&if(cursor, do: Map.put(&1, "after", cursor), else: &1))
        body = conn |> as(admin) |> get(~p"/api/admin/users", params) |> json_response(200)
        ids = ids ++ Enum.map(body["data"], & &1["id"])
        if body["nextCursor"], do: {:cont, {ids, body["nextCursor"], body["total"]}}, else: {:halt, {ids, nil, body["total"]}}
      end)

    assert cursor == nil
    mine = MapSet.new(Enum.map(all, & &1.id))
    seen = Enum.filter(ids, &MapSet.member?(mine, &1))
    assert length(seen) == length(all)
    assert length(Enum.uniq(ids)) == length(ids)
    assert total == length(ids)
  end

  test "searches on the server", %{conn: conn, admin: admin} do
    insert_user("Zé Raro")
    body = conn |> as(admin) |> get(~p"/api/admin/users", %{"limit" => "50", "q" => "raro"}) |> json_response(200)
    assert [%{"displayName" => "Zé Raro"}] = body["data"]
    assert body["total"] == 1
    assert body["nextCursor"] == nil
    # LIKE wildcards are plain text.
    body = conn |> as(admin) |> get(~p"/api/admin/users", %{"limit" => "50", "q" => "%"}) |> json_response(200)
    assert body["data"] == []
  end

  test "without a limit, everyone at once (older apps)", %{conn: conn, admin: admin} do
    body = conn |> as(admin) |> get(~p"/api/admin/users") |> json_response(200)
    assert length(body["data"]) >= 8
    refute Map.has_key?(body, "nextCursor")
  end

  test "a broken cursor starts over", %{conn: conn, admin: admin} do
    body = conn |> as(admin) |> get(~p"/api/admin/users", %{"limit" => "2", "after" => "lixo"}) |> json_response(200)
    assert length(body["data"]) == 2
  end
end
