defmodule DissonanceWeb.ServerBannerTest do
  @moduledoc "The server's cover gradient (two colours) set from the server settings."

  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Servers

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "banner_#{n}@example.com",
      google_sub: "banner_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  test "the owner saves both colours and the server returns them", %{conn: conn} do
    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa Azul"})

    data =
      conn
      |> as(owner)
      |> patch(~p"/api/servers/#{server.id}", %{banner_from: "#7667F5", banner_to: "#35C98A"})
      |> json_response(200)
      |> Map.fetch!("data")

    assert data["bannerFrom"] == "#7667F5"
    assert data["bannerTo"] == "#35C98A"
  end

  test "a colour that is not #RRGGBB is refused", %{conn: conn} do
    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa Azul"})

    conn
    |> as(owner)
    |> patch(~p"/api/servers/#{server.id}", %{banner_from: "red", banner_to: "#35C98A"})
    |> json_response(422)
  end

  test "a member without manage server cannot change it", %{conn: conn} do
    owner = insert_user("Dona")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa Azul"})
    {:ok, invite} = Servers.create_invite(server, owner)
    member = insert_user("Membro")
    conn |> as(member) |> post(~p"/api/servers/join", %{code: invite.code}) |> json_response(200)

    conn
    |> as(member)
    |> patch(~p"/api/servers/#{server.id}", %{banner_from: "#7667F5", banner_to: "#35C98A"})
    |> json_response(403)
  end
end
