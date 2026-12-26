defmodule DissonanceWeb.RoleController do
  @moduledoc """
  Server roles: list, create, edit, delete, reorder, and give/take them from members.
  Permission and hierarchy rules live in `Dissonance.Servers`.
  """
  use DissonanceWeb, :controller

  alias Dissonance.Servers
  alias Dissonance.Servers.{Role, ServerMember}
  alias Dissonance.Repo

  plug DissonanceWeb.ServerMemberPlug

  # GET /api/servers/:server_id/roles
  def index(conn, _params) do
    server = conn.assigns.server
    counts = Servers.role_member_counts(server)
    # A platform admin inside hidden is not counted, as in the member list.
    member_total = Dissonance.Plans.member_count(server.id)

    roles =
      server
      |> Servers.list_roles()
      |> Enum.map(fn role ->
        count = if role.is_default, do: member_total, else: Map.get(counts, role.id, 0)
        serialize_role(role, count)
      end)

    json(conn, %{data: roles})
  end

  # POST /api/servers/:server_id/roles
  def create(conn, params) do
    conn.assigns.server
    |> Servers.create_role(conn.assigns.membership, params)
    |> respond(conn, :created)
  end

  # PATCH /api/servers/:server_id/roles/:id
  def update(conn, %{"id" => id} = params) do
    with {:ok, role} <- fetch_role(conn, id) do
      role
      |> Servers.update_role(conn.assigns.membership, params)
      |> respond(conn, :ok)
    else
      error -> respond(error, conn, :ok)
    end
  end

  # DELETE /api/servers/:server_id/roles/:id
  def delete(conn, %{"id" => id}) do
    with {:ok, role} <- fetch_role(conn, id),
         {:ok, _} <- Servers.delete_role(role, conn.assigns.membership) do
      send_resp(conn, :no_content, "")
    else
      error -> respond(error, conn, :ok)
    end
  end

  # PUT /api/servers/:server_id/roles/order  body: {"roleIds": [top, ..., bottom]}
  def reorder(conn, params) do
    case Servers.reorder_roles(conn.assigns.server, conn.assigns.membership, params["roleIds"]) do
      {:ok, roles} -> json(conn, %{data: Enum.map(roles, &serialize_role(&1, nil))})
      error -> respond(error, conn, :ok)
    end
  end

  # PUT /api/servers/:server_id/members/:user_id/roles/:role_id
  def add_member_role(conn, %{"user_id" => user_id, "role_id" => role_id}) do
    with {:ok, member} <- fetch_member(conn, user_id),
         {:ok, role} <- fetch_role(conn, role_id),
         {:ok, _} <- Servers.add_member_role(member, role, conn.assigns.membership) do
      send_resp(conn, :no_content, "")
    else
      error -> respond(error, conn, :ok)
    end
  end

  # DELETE /api/servers/:server_id/members/:user_id/roles/:role_id
  def remove_member_role(conn, %{"user_id" => user_id, "role_id" => role_id}) do
    with {:ok, member} <- fetch_member(conn, user_id),
         {:ok, role} <- fetch_role(conn, role_id),
         {:ok, _} <- Servers.remove_member_role(member, role, conn.assigns.membership) do
      send_resp(conn, :no_content, "")
    else
      error -> respond(error, conn, :ok)
    end
  end

  # ---------------------------------------------------------------------------

  defp fetch_role(conn, id) do
    case Servers.get_role(id) do
      %Role{server_id: server_id} = role when server_id == conn.assigns.server.id -> {:ok, role}
      _ -> {:error, :not_found}
    end
  end

  defp fetch_member(conn, user_id) do
    case Repo.get_by(ServerMember, server_id: conn.assigns.server.id, user_id: user_id) do
      nil -> {:error, :not_found}
      member -> {:ok, member}
    end
  end

  defp respond({:ok, %Role{} = role}, conn, status) do
    conn |> put_status(status) |> json(%{data: serialize_role(role, nil)})
  end

  defp respond({:error, %Ecto.Changeset{} = cs}, conn, _status) do
    conn
    |> put_status(:unprocessable_entity)
    |> json(%{errors: Ecto.Changeset.traverse_errors(cs, fn {msg, _} -> msg end)})
  end

  defp respond({:error, :forbidden}, conn, _), do: error(conn, :forbidden, "insufficient permissions")
  defp respond({:error, :hierarchy}, conn, _), do: error(conn, :forbidden, "role_hierarchy")
  defp respond({:error, :default_role}, conn, _), do: error(conn, :unprocessable_entity, "default_role")
  defp respond({:error, :not_found}, conn, _), do: error(conn, :not_found, "role not found")
  defp respond({:error, reason}, conn, _), do: error(conn, :unprocessable_entity, to_string(reason))

  defp error(conn, status, message), do: conn |> put_status(status) |> json(%{error: message})

  defp serialize_role(r, member_count) do
    %{
      id: r.id,
      name: r.name,
      permissions: r.permissions,
      position: r.position,
      isDefault: r.is_default,
      color: r.color,
      hoist: r.hoist,
      memberCount: member_count
    }
  end
end
