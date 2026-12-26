defmodule DissonanceWeb.RailControllerTest do
  @moduledoc "HTTP checks for the server rail."

  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.User

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "railhttp_#{n}@example.com",
      google_sub: "railhttp_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  test "both routes reject anonymous users", %{conn: conn} do
    assert get(conn, "/api/rail").status in [401, 403]
    assert put(conn, "/api/rail", %{items: []}).status in [401, 403]
  end

  test "read, save and read back", %{conn: conn} do
    me = insert_user("Ana")
    {:ok, a} = Servers.create_server(me, %{name: "Alfa"})
    {:ok, b} = Servers.create_server(me, %{name: "Bravo"})

    assert %{"items" => [%{"server" => a_id}, %{"server" => b_id}]} =
             conn |> as(me) |> get("/api/rail") |> json_response(200)

    assert {a_id, b_id} == {a.id, b.id}

    folder = %{"folder" => "f1", "name" => "Amigos", "color" => 1, "servers" => [b.id, a.id]}

    assert %{"items" => [^folder]} =
             conn |> as(me) |> put("/api/rail", %{items: [folder]}) |> json_response(200)

    assert %{"items" => [^folder]} = conn |> as(me) |> get("/api/rail") |> json_response(200)
  end

  test "a malformed rail is refused", %{conn: conn} do
    me = insert_user("Ana")
    conn = as(conn, me)

    assert conn |> put("/api/rail", %{items: [%{"server" => "nope"}]}) |> json_response(422)
    assert conn |> put("/api/rail", %{}) |> json_response(422)
  end
end
