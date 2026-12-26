defmodule Dissonance.RolesTest do
  use Dissonance.DataCase, async: true

  alias Dissonance.Accounts.User
  alias Dissonance.Servers
  alias Dissonance.Servers.{Permissions, Role}

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "roles_#{n}@example.com", google_sub: "roles_sub_#{n}", display_name: name})
    |> Repo.insert!()
  end

  defp role(server, name), do: Repo.get_by!(Role, server_id: server.id, name: name)

  defp join_member(server, name, roles \\ []) do
    owner = owner_membership(server)
    {:ok, member} = Servers.add_member(server, insert_user(name))
    Enum.each(roles, fn r -> {:ok, _} = Servers.add_member_role(member, r, owner) end)
    member
  end

  # Role ids (top first) with `role` moved to the top.
  defp reorder_to_top(server, role) do
    ids = server |> Servers.list_roles() |> Enum.reject(& &1.is_default) |> Enum.map(& &1.id)
    [role.id | List.delete(ids, role.id)]
  end

  defp owner_membership(server) do
    Servers.get_membership(server, Repo.get!(User, server.owner_id))
  end

  setup do
    {:ok, server} = Servers.create_server(insert_user("Dono"), %{name: "Casa"})
    Dissonance.RoleFixtures.add_suggested_roles(server)
    %{server: server, owner: owner_membership(server)}
  end

  describe "permissions" do
    test "the owner has everything and a new member only has the default role", %{server: server, owner: owner} do
      assert Servers.member_permissions(owner) == Permissions.all_permissions()

      member = join_member(server, "Novo")
      assert Servers.member_permissions(member) == role(server, "Member").permissions
      refute Servers.has_permission?(member, Permissions.manage_roles())
    end

    test "a member's permissions are the union of all their roles", %{server: server, owner: owner} do
      {:ok, invites} = Servers.create_role(server, owner, %{"name" => "Convites", "permissions" => Permissions.manage_invites()})
      {:ok, channels} = Servers.create_role(server, owner, %{"name" => "Canais", "permissions" => Permissions.manage_channels()})
      member = join_member(server, "Ana", [invites, channels])

      assert Servers.has_permission?(member, Permissions.manage_invites())
      assert Servers.has_permission?(member, Permissions.manage_channels())
      assert Servers.has_permission?(member, Permissions.send_messages())
      refute Servers.has_permission?(member, Permissions.manage_server())

      {:ok, _} = Servers.remove_member_role(member, channels, owner)
      refute Servers.has_permission?(member, Permissions.manage_channels())
    end

    test "a new server only has @everyone, and the owner holds no role" do
      {:ok, server} = Servers.create_server(insert_user("Nova"), %{name: "Nova"})

      assert [%Role{name: "Member", is_default: true}] = Servers.list_roles(server)
      owner = owner_membership(server)
      assert Servers.top_role_position(owner) == -1
      assert Servers.member_permissions(owner) == Permissions.all_permissions()
    end
  end

  describe "hierarchy" do
    test "a member without manage roles cannot create roles", %{server: server} do
      member = join_member(server, "Bia")
      assert {:error, :forbidden} = Servers.create_role(server, member, %{"name" => "X"})
    end

    test "an admin only manages roles below their own", %{server: server} do
      admin = join_member(server, "Admin", [role(server, "Admin")])

      assert {:error, :hierarchy} = Servers.update_role(role(server, "Admin"), admin, %{"name" => "Chefe"})
      assert {:ok, %Role{name: "Mods"}} = Servers.update_role(role(server, "Moderator"), admin, %{"name" => "Mods"})

      assert {:error, :hierarchy} = Servers.add_member_role(join_member(server, "Caio"), role(server, "Admin"), admin)
      assert {:ok, _} = Servers.add_member_role(join_member(server, "Duda"), role(server, "Mods"), admin)
    end

    test "assigning a role can't hand out more than the actor holds", %{server: server, owner: owner} do
      # Ranked above Moderator, but with "manage roles" only.
      {:ok, manager} = Servers.create_role(server, owner, %{"name" => "Gerente", "permissions" => Permissions.manage_roles()})
      {:ok, _} = Servers.reorder_roles(server, owner, reorder_to_top(server, manager))
      manager_member = join_member(server, "Gil", [Repo.get!(Role, manager.id)])
      mod = role(server, "Moderator")

      # Not to themselves, nor to anyone else: Moderator carries permissions they lack.
      assert {:error, :hierarchy} = Servers.add_member_role(manager_member, mod, manager_member)
      assert {:error, :hierarchy} = Servers.add_member_role(join_member(server, "Ivo"), mod, manager_member)

      # A role with nothing more than theirs is fine, for themselves too.
      {:ok, plain} = Servers.create_role(server, owner, %{"name" => "Leitor", "permissions" => 0})
      assert {:ok, _} = Servers.add_member_role(manager_member, plain, manager_member)
    end

    test "nobody changes the roles of someone ranked at or above them", %{server: server, owner: owner} do
      admin = join_member(server, "Ana", [role(server, "Admin")])
      other_admin = join_member(server, "Beto", [role(server, "Admin")])
      {:ok, plain} = Servers.create_role(server, owner, %{"name" => "Leitor", "permissions" => 0})

      assert {:error, :hierarchy} = Servers.add_member_role(other_admin, plain, admin)
      assert {:error, :hierarchy} = Servers.add_member_role(owner, plain, admin)
      assert {:ok, _} = Servers.add_member_role(join_member(server, "Caio"), plain, admin)
      # The owner can change anyone's.
      assert {:ok, _} = Servers.add_member_role(other_admin, plain, owner)
    end

    test "nobody grants a permission they do not have", %{server: server, owner: owner} do
      {:ok, manager} =
        Servers.create_role(server, owner, %{"name" => "Gerente", "permissions" => Permissions.manage_roles()})

      member = join_member(server, "Edu", [manager])

      assert {:error, :hierarchy} =
               Servers.create_role(server, member, %{"name" => "Dono 2", "permissions" => Permissions.manage_server()})

      assert {:ok, _} =
               Servers.create_role(server, member, %{"name" => "Voz", "permissions" => Permissions.connect_voice()})
    end

    test "roles created without a name get numbered default names", %{server: server, owner: owner} do
      assert {:ok, %Role{name: "novo cargo"}} = Servers.create_role(server, owner, %{})
      assert {:ok, %Role{name: "novo cargo 2"}} = Servers.create_role(server, owner, %{})
    end

    test "new roles go to the bottom, above the default role", %{server: server, owner: owner} do
      {:ok, created} = Servers.create_role(server, owner, %{"name" => "Musico"})
      roles = Servers.list_roles(server)

      assert List.last(roles).is_default
      assert Enum.at(roles, -2).id == created.id
    end
  end

  describe "default role" do
    test "cannot be deleted, renamed or handed out", %{server: server, owner: owner} do
      default = role(server, "Member")

      assert {:error, :default_role} = Servers.delete_role(default, owner)
      assert {:ok, %Role{name: "Member", permissions: 32}} =
               Servers.update_role(default, owner, %{"name" => "Todos", "permissions" => 32})

      assert {:error, :default_role} = Servers.add_member_role(join_member(server, "Fábio"), default, owner)
    end
  end

  describe "reorder" do
    test "the owner can reorder every role", %{server: server, owner: owner} do
      ids = server |> Servers.list_roles() |> Enum.reject(& &1.is_default) |> Enum.map(& &1.id)
      reversed = Enum.reverse(ids)

      assert {:ok, roles} = Servers.reorder_roles(server, owner, reversed)
      assert roles |> Enum.reject(& &1.is_default) |> Enum.map(& &1.id) == reversed
    end

    test "an admin cannot move roles at or above their own", %{server: server} do
      admin = join_member(server, "Gabi", [role(server, "Admin")])
      [admin_id, mod_id] = server |> Servers.list_roles() |> Enum.reject(& &1.is_default) |> Enum.map(& &1.id)

      assert {:error, :hierarchy} = Servers.reorder_roles(server, admin, [mod_id, admin_id])
      assert {:error, :invalid_order} = Servers.reorder_roles(server, admin, [admin_id])
    end
  end
end
