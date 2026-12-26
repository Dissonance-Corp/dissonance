defmodule DissonanceWeb.ServerControllerTest do
  @moduledoc """
  A server's life through the API: create, read, edit, invite, join, leave, delete. With who
  may and may not do each step (owner, plain member, outsider).
  """
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.{Accounts, Servers}
  alias Dissonance.Accounts.User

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

  setup %{conn: conn} do
    owner = user("dono")
    member = user("membro")
    outsider = user("fora")

    %{"data" => %{"id" => id}} = conn |> as(owner) |> post(~p"/api/servers", %{name: "Casa"}) |> json_response(201)
    server = Servers.get_server(id)
    {:ok, _} = Servers.add_member(server, member)

    %{owner: owner, member: member, outsider: outsider, server: server}
  end

  describe "create and read" do
    test "a server needs a name", %{conn: conn, owner: owner} do
      assert %{"errors" => %{"name" => _}} = conn |> as(owner) |> post(~p"/api/servers", %{name: ""}) |> json_response(422)
    end

    test "my list has the servers I'm in, and only those", %{conn: conn, member: member, outsider: outsider, server: server} do
      assert [%{"id" => id}] = conn |> as(member) |> get(~p"/api/servers") |> json_response(200) |> Map.get("data")
      assert id == server.id
      assert [] = conn |> as(outsider) |> get(~p"/api/servers") |> json_response(200) |> Map.get("data")
    end

    test "the detail is for members only", %{conn: conn, member: member, outsider: outsider, server: server} do
      data = conn |> as(member) |> get(~p"/api/servers/#{server.id}") |> json_response(200) |> Map.get("data")
      assert data["name"] == "Casa"
      assert length(data["members"]) == 2
      assert Enum.any?(data["roles"], & &1["isDefault"])

      assert conn |> as(outsider) |> get(~p"/api/servers/#{server.id}") |> json_response(403)
      assert conn |> as(member) |> get(~p"/api/servers/#{Ecto.UUID.generate()}") |> json_response(404)
    end

    test "nothing without signing in", %{conn: conn, server: server} do
      assert conn |> get(~p"/api/servers") |> json_response(401)
      assert conn |> get(~p"/api/servers/#{server.id}") |> json_response(401)
    end
  end

  describe "edit" do
    test "the owner renames it; a plain member can't", %{conn: conn, owner: owner, member: member, server: server} do
      assert %{"data" => %{"name" => "Casa Nova"}} =
               conn |> as(owner) |> patch(~p"/api/servers/#{server.id}", %{name: "Casa Nova"}) |> json_response(200)

      assert conn |> as(member) |> patch(~p"/api/servers/#{server.id}", %{name: "Minha"}) |> json_response(403)
      assert Servers.get_server(server.id).name == "Casa Nova"
    end

    test "the icon is a picture uploaded here, or none", %{conn: conn, owner: owner, server: server} do
      for address <- ["https://tracker.example/pixel.png", "//tracker.example/x.png", "/uploads/../x", "javascript:alert(1)"] do
        assert build_conn() |> as(owner) |> patch(~p"/api/servers/#{server.id}", %{icon_url: address}) |> json_response(422)
      end

      assert %{"data" => %{"iconUrl" => "/uploads/abc.webp"}} =
               conn |> as(owner) |> patch(~p"/api/servers/#{server.id}", %{icon_url: "/uploads/abc.webp"}) |> json_response(200)

      assert %{"data" => %{"iconUrl" => nil}} =
               build_conn() |> as(owner) |> patch(~p"/api/servers/#{server.id}", %{icon_url: nil}) |> json_response(200)

      # A name change keeps an icon from before, whatever its address.
      Repo.update!(Ecto.Changeset.change(Servers.get_server(server.id), icon_url: "https://old.example/icon.png"))
      assert build_conn() |> as(owner) |> patch(~p"/api/servers/#{server.id}", %{name: "Outro"}) |> json_response(200)
    end

    test "an outsider gets 403, a missing server 404", %{conn: conn, outsider: outsider, owner: owner, server: server} do
      assert conn |> as(outsider) |> patch(~p"/api/servers/#{server.id}", %{name: "X"}) |> json_response(403)
      assert conn |> as(owner) |> patch(~p"/api/servers/#{Ecto.UUID.generate()}", %{name: "X"}) |> json_response(404)
    end

    test "the welcome channel must be a text channel of this server", %{conn: conn, owner: owner, server: server} do
      assert %{"error" => "invalid_welcome_channel"} =
               conn
               |> as(owner)
               |> patch(~p"/api/servers/#{server.id}", %{welcome_channel_id: Ecto.UUID.generate()})
               |> json_response(422)
    end
  end

  describe "invites" do
    test "the owner creates, lists and revokes; a plain member can't", ctx do
      %{conn: conn, owner: owner, member: member, server: server} = ctx

      %{"data" => %{"code" => code, "maxUses" => 3}} =
        conn |> as(owner) |> post(~p"/api/servers/#{server.id}/invites", %{max_uses: 3}) |> json_response(201)

      assert [%{"code" => ^code}] = conn |> as(owner) |> get(~p"/api/servers/#{server.id}/invites") |> json_response(200) |> Map.get("data")

      assert conn |> as(member) |> post(~p"/api/servers/#{server.id}/invites", %{}) |> json_response(403)
      assert conn |> as(member) |> get(~p"/api/servers/#{server.id}/invites") |> json_response(403)
      assert conn |> as(member) |> delete(~p"/api/servers/#{server.id}/invites/#{code}") |> json_response(403)

      assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/invites/#{code}") |> response(204)
      assert [] = conn |> as(owner) |> get(~p"/api/servers/#{server.id}/invites") |> json_response(200) |> Map.get("data")
    end

    test "anyone can preview a valid invite; a used-up one is gone", ctx do
      %{conn: conn, owner: owner, outsider: outsider, server: server} = ctx
      {:ok, invite} = Servers.create_invite(server, owner, max_uses: 1)

      assert %{"data" => %{"serverName" => "Casa", "uses" => 0}} = conn |> get(~p"/api/invites/#{invite.code}") |> json_response(200)
      assert conn |> get(~p"/api/invites/nope") |> json_response(404)

      assert %{"data" => %{"id" => _}} = conn |> as(outsider) |> post(~p"/api/servers/join", %{code: invite.code}) |> json_response(200)
      assert conn |> get(~p"/api/invites/#{invite.code}") |> json_response(410)
    end

    test "joining: unknown code, already a member, banned, used up", ctx do
      %{conn: conn, owner: owner, member: member, outsider: outsider, server: server} = ctx
      {:ok, invite} = Servers.create_invite(server, owner, max_uses: 1)

      assert conn |> as(outsider) |> post(~p"/api/servers/join", %{code: "nope"}) |> json_response(404)
      assert conn |> as(outsider) |> post(~p"/api/servers/join", %{}) |> json_response(400)
      # Already in it: the answer names the server, for the app to open it.
      assert %{"error" => "already a member", "serverId" => server_id} =
               conn |> as(member) |> post(~p"/api/servers/join", %{code: invite.code}) |> json_response(409)

      assert server_id == server.id

      banned = user("banido")
      {:ok, banned_member} = Servers.add_member(server, banned)
      {:ok, _} = Servers.ban_member(banned_member, Servers.get_membership(server, owner))
      assert conn |> as(banned) |> post(~p"/api/servers/join", %{code: invite.code}) |> json_response(403)

      assert conn |> as(outsider) |> post(~p"/api/servers/join", %{code: invite.code}) |> json_response(200)
      assert conn |> as(user("tarde")) |> post(~p"/api/servers/join", %{code: invite.code}) |> json_response(410)
    end
  end

  describe "leave and delete" do
    test "a member leaves; the owner can't", %{conn: conn, owner: owner, member: member, server: server} do
      assert conn |> as(member) |> delete(~p"/api/servers/#{server.id}/members/me") |> response(204)
      refute Servers.member?(server, member)

      assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}/members/me") |> json_response(400)
    end

    test "only the owner deletes, and only with confirm=true", %{conn: conn, owner: owner, member: member, server: server} do
      assert conn |> as(member) |> delete(~p"/api/servers/#{server.id}?confirm=true") |> json_response(403)
      assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}") |> json_response(400)
      assert Servers.get_server(server.id)

      assert conn |> as(owner) |> delete(~p"/api/servers/#{server.id}?confirm=true") |> response(204)
      refute Servers.get_server(server.id)
    end
  end
end
