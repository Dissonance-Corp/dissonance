defmodule DissonanceWeb.WowArmoryControllerTest do
  # Not async: o desvio de HTTP vem do env da aplicação.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.{Accounts, Profiles, Servers}
  alias Dissonance.Accounts.User

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "wa_#{n}@example.com",
      google_sub: "wa_sub_#{n}",
      display_name: "WA #{n}"
    })
    |> Repo.insert!()
  end

  defp authed(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp armory_stub do
    Req.Test.stub(Dissonance.WowArmory, fn conn ->
      case conn.request_path do
        "/en-us/forever/us/armory/character" ->
          model = %{
            "enum" => "CHARACTER",
            "page" => %{"page" => 1, "total" => 1},
            "results" => [
              %{
                "slug" => "merma-coisa",
                "name" => "Merma",
                "level" => 17,
                "class" => %{"enum" => "WARRIOR"},
                "race" => %{"enum" => "UNDEAD"}
              }
            ]
          }

          Req.Test.html(conn, ~s(<script id="model">model = #{Jason.encode!(model)};</script>))

        _ ->
          model = %{
            "reactMounts" => [
              %{"initialState" => %{"character" => %{"name" => "Merma", "surname" => "Coisa", "level" => 17}}}
            ]
          }

          Req.Test.html(conn, ~s(<script id="model">model = #{Jason.encode!(model)};</script>))
      end
    end)
  end

  setup do
    Application.put_env(:dissonance, :armory_http, plug: {Req.Test, Dissonance.WowArmory})

    case Redix.command(:redix, ["KEYS", "wowarmory:*"]) do
      {:ok, [_ | _] = keys} -> Redix.command(:redix, ["DEL" | keys])
      _ -> :ok
    end

    on_exit(fn -> Application.delete_env(:dissonance, :armory_http) end)
    armory_stub()

    # o dono joga WoW (o addon manda o personagem) e deixa a atividade de jogos ligada
    {:ok, owner} = Accounts.update_user(insert_user(), %{show_game_activity: true})

    {:ok, _} =
      Profiles.record_activity(owner, "World of Warcraft", %{
        "name" => "Merma",
        "classFile" => "WARRIOR",
        "raceFile" => "Scourge",
        "level" => 17
      })

    mate = insert_user()
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, _} = Servers.add_member(server, mate)

    %{owner: owner, mate: mate, stranger: insert_user()}
  end

  test "exige autenticação", %{conn: conn, owner: owner} do
    assert conn |> get(~p"/api/users/#{owner.id}/wow-armory") |> json_response(401)
  end

  test "o dono e quem divide servidor com ele veem o personagem, sem configurar nada", %{
    conn: conn,
    owner: owner,
    mate: mate
  } do
    body = conn |> authed(owner) |> get(~p"/api/users/#{owner.id}/wow-armory?locale=pt-BR") |> json_response(200)
    assert body["data"]["name"] == "Merma"
    assert body["data"]["url"] =~ "/pt-br/forever/us/armory/character/merma-coisa"

    body = conn |> authed(mate) |> get(~p"/api/users/#{owner.id}/wow-armory") |> json_response(200)
    assert body["data"]["surname"] == "Coisa"
  end

  test "estranho recebe 404", %{conn: conn, owner: owner, stranger: stranger} do
    assert conn |> authed(stranger) |> get(~p"/api/users/#{owner.id}/wow-armory") |> json_response(404)
  end

  test "com a atividade de jogos desligada só o dono vê", %{conn: conn, owner: owner, mate: mate} do
    {:ok, owner} = Accounts.update_user(owner, %{show_game_activity: false})

    assert conn |> authed(mate) |> get(~p"/api/users/#{owner.id}/wow-armory") |> json_response(404)
    assert conn |> authed(owner) |> get(~p"/api/users/#{owner.id}/wow-armory") |> json_response(200)
  end

  test "o parâmetro character escolhe um personagem do dono, e só da lista dele", %{
    conn: conn,
    owner: owner,
    mate: mate
  } do
    {:ok, %{wowCharacters: [%{key: key}]}} = Profiles.get_profile(owner, owner.id)

    body =
      conn |> authed(mate) |> get(~p"/api/users/#{owner.id}/wow-armory?character=#{key}") |> json_response(200)

    assert body["data"]["name"] == "Merma"

    assert conn
           |> authed(mate)
           |> get(~p"/api/users/#{owner.id}/wow-armory?character=qualquer-reino")
           |> json_response(404)
  end

  test "quem nunca jogou WoW (sem personagem) é 404", %{conn: conn, mate: mate} do
    assert conn |> authed(mate) |> get(~p"/api/users/#{mate.id}/wow-armory") |> json_response(404)
  end

  test "Armory fora do ar vira 502", %{conn: conn, owner: owner} do
    Req.Test.stub(Dissonance.WowArmory, fn conn -> Plug.Conn.send_resp(conn, 403, "no") end)
    assert conn |> authed(owner) |> get(~p"/api/users/#{owner.id}/wow-armory") |> json_response(502)
  end
end
