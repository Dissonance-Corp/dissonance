defmodule DissonanceWeb.ServerScopeTest do
  @moduledoc """
  A permission in one server acts only on that server's things.

  Before, the owner of any server (every permission there) could revoke another server's
  invite through their own server's URL, and put one of their channels into another
  server's category, where its name showed up in that server's channel list.
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Channels
  alias Dissonance.Channels.{Category, Channel}
  alias Dissonance.Servers
  alias Dissonance.Servers.Invite

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "scope_#{n}@example.com", google_sub: "scope_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    alice = insert_user("Alice")
    mallory = insert_user("Mallory")
    {:ok, alice_server} = Servers.create_server(alice, %{name: "Alice's"})
    {:ok, mallory_server} = Servers.create_server(mallory, %{name: "Mallory's"})
    {:ok, alice_category} = Channels.create_category(alice_server, %{name: "Geral"})
    %{alice: alice, mallory: mallory, alice_server: alice_server, mallory_server: mallory_server, alice_category: alice_category}
  end

  describe "invites" do
    test "another server's invite can't be revoked", %{conn: conn} = ctx do
      {:ok, invite} = Servers.create_invite(ctx.alice_server, ctx.alice)

      conn
      |> as(ctx.mallory)
      |> delete(~p"/api/servers/#{ctx.mallory_server.id}/invites/#{invite.code}")
      |> json_response(404)

      assert Repo.get_by(Invite, code: invite.code)
    end

    test "the server's own invite still can", %{conn: conn} = ctx do
      {:ok, invite} = Servers.create_invite(ctx.alice_server, ctx.alice)

      conn
      |> as(ctx.alice)
      |> delete(~p"/api/servers/#{ctx.alice_server.id}/invites/#{invite.code}")
      |> response(204)

      refute Repo.get_by(Invite, code: invite.code)
    end
  end

  describe "categories" do
    test "a new channel can't go into another server's category", %{conn: conn} = ctx do
      conn
      |> as(ctx.mallory)
      |> post(~p"/api/servers/#{ctx.mallory_server.id}/channels", %{name: "golpe", category_id: ctx.alice_category.id})
      |> json_response(422)

      refute Repo.get_by(Channel, server_id: ctx.mallory_server.id, name: "golpe")
    end

    test "a channel can't be moved into another server's category", %{conn: conn} = ctx do
      channel = Repo.get_by!(Channel, server_id: ctx.mallory_server.id, is_default: true)

      conn
      |> as(ctx.mallory)
      |> patch(~p"/api/servers/#{ctx.mallory_server.id}/channels/#{channel.id}", %{category_id: ctx.alice_category.id})
      |> json_response(422)

      assert Repo.get!(Channel, channel.id).category_id != ctx.alice_category.id
    end

    test "a category of the same server is fine", %{conn: conn} = ctx do
      {:ok, own} = Channels.create_category(ctx.mallory_server, %{name: "Minha"})
      channel = Repo.get_by!(Channel, server_id: ctx.mallory_server.id, is_default: true)

      conn
      |> as(ctx.mallory)
      |> patch(~p"/api/servers/#{ctx.mallory_server.id}/channels/#{channel.id}", %{category_id: own.id})
      |> json_response(200)

      assert Repo.get!(Channel, channel.id).category_id == own.id
    end

    test "a server's category list shows only its own channels", ctx do
      # A channel placed there before the fix (straight in the database).
      Repo.insert!(%Channel{
        name: "intruso",
        type: "text",
        server_id: ctx.mallory_server.id,
        category_id: ctx.alice_category.id
      })

      names =
        ctx.alice_server
        |> Channels.list_categories()
        |> Enum.flat_map(fn
          %Category{channels: channels} -> Enum.map(channels, & &1.name)
          _ -> []
        end)

      refute "intruso" in names
    end
  end
end
