defmodule DissonanceWeb.ChannelControllerTest do
  @moduledoc """
  Channels and categories through the API: list, create, edit, delete. Changing them needs
  "manage channels"; a plain member only reads; an outsider gets nothing.
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel

  defp user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "#{name}_#{n}@example.com", google_sub: "#{name}_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    owner = user("dono")
    member = user("membro")
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, _} = Servers.add_member(server, member)
    default = Repo.get_by!(Channel, server_id: server.id, is_default: true)
    %{owner: owner, member: member, outsider: user("fora"), server: server, default: default}
  end

  test "members list the categories with their channels; outsiders can't", ctx do
    %{conn: conn, member: member, outsider: outsider, server: server} = ctx

    assert [%{"name" => "General", "channels" => [%{"name" => "geral"}]}] =
             conn |> as(member) |> get(~p"/api/servers/#{server.id}/channels") |> json_response(200) |> Map.get("data")

    assert conn |> as(outsider) |> get(~p"/api/servers/#{server.id}/channels") |> json_response(403)
  end

  test "the owner creates text and voice channels and categories", %{conn: conn, owner: owner, server: server} do
    %{"data" => %{"id" => cat_id}} =
      conn |> as(owner) |> post(~p"/api/servers/#{server.id}/categories", %{name: "Jogos"}) |> json_response(201)

    assert %{"data" => %{"name" => "lounge", "type" => "voice"}} =
             conn
             |> as(owner)
             |> post(~p"/api/servers/#{server.id}/channels", %{name: "lounge", type: "voice", category_id: cat_id})
             |> json_response(201)

    assert %{"data" => %{"type" => "text"}} =
             conn |> as(owner) |> post(~p"/api/servers/#{server.id}/channels", %{name: "memes"}) |> json_response(201)
  end

  test "a channel needs a name", %{conn: conn, owner: owner, server: server} do
    assert conn |> as(owner) |> post(~p"/api/servers/#{server.id}/channels", %{name: ""}) |> json_response(422)
  end

  test "a plain member can't create, edit or delete", %{conn: conn, member: member, server: server, default: default} do
    assert conn |> as(member) |> post(~p"/api/servers/#{server.id}/channels", %{name: "x"}) |> json_response(403)
    assert conn |> as(member) |> post(~p"/api/servers/#{server.id}/categories", %{name: "x"}) |> json_response(403)
    assert conn |> as(member) |> patch(~p"/api/servers/#{server.id}/channels/#{default.id}", %{name: "y"}) |> json_response(403)
    assert conn |> as(member) |> delete(~p"/api/servers/#{server.id}/channels/#{default.id}") |> json_response(403)
  end

  test "editing: rename, topic and slowmode; the default channel keeps its name", ctx do
    %{conn: conn, owner: owner, server: server, default: default} = ctx

    %{"data" => %{"id" => id}} =
      conn |> as(owner) |> post(~p"/api/servers/#{server.id}/channels", %{name: "conversa"}) |> json_response(201)

    assert %{"data" => %{"name" => "bate-papo", "topic" => "tudo", "slowmodeSeconds" => 10}} =
             conn
             |> as(owner)
             |> patch(~p"/api/servers/#{server.id}/channels/#{id}", %{name: "bate-papo", topic: "tudo", slowmode_seconds: 10})
             |> json_response(200)

    assert Repo.get!(Channel, id).slowmode_seconds == 10

    # The apps read it with the server (channel list, composer mark).
    detail = conn |> as(owner) |> get(~p"/api/servers/#{server.id}") |> json_response(200)
    channels = detail["data"]["channels"] ++ Enum.flat_map(detail["data"]["categories"] || [], & &1["channels"])
    assert %{"slowmodeSeconds" => 10} = Enum.find(channels, &(&1["id"] == id))
    assert %{"slowmodeSeconds" => 0} = Enum.find(channels, &(&1["id"] == default.id))

    assert %{"errors" => %{"name" => ["default_channel"]}} =
             conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/channels/#{default.id}", %{name: "outro"}) |> json_response(422)
  end

  test "a channel of another server, or one that doesn't exist, is not found", ctx do
    %{conn: conn, owner: owner, server: server} = ctx
    {:ok, other} = Servers.create_server(owner, %{name: "Outra"})
    theirs = Repo.get_by!(Channel, server_id: other.id, is_default: true)

    assert conn |> as(owner) |> patch(~p"/api/servers/#{server.id}/channels/#{theirs.id}", %{name: "x"}) |> json_response(404)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/channels/#{theirs.id}") |> json_response(404)
    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/channels/#{Ecto.UUID.generate()}") |> json_response(404)
    assert Repo.get(Channel, theirs.id)
  end

  test "deleting: any channel but the default one", %{conn: conn, owner: owner, server: server, default: default} do
    %{"data" => %{"id" => id}} =
      conn |> as(owner) |> post(~p"/api/servers/#{server.id}/channels", %{name: "tmp"}) |> json_response(201)

    assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/channels/#{id}") |> response(204)
    refute Repo.get(Channel, id)

    assert %{"error" => "default_channel"} =
             conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/channels/#{default.id}") |> json_response(422)
  end
end
