defmodule DissonanceWeb.AdminSecurityController do
  @moduledoc """
  The admin panel's "Ataques" tab (admins only, see `Dissonance.Security`):

  - `GET /api/admin/security` — the last hour minute by minute, the addresses causing the most
    trouble, the status, how the backend is doing and the blocks in force.
  - `POST /api/admin/security/blocks` — `{ip, minutes, reason}`: blocks an address (`minutes`
    one of 60, 1440, 10080, or null for until unblocked).
  - `DELETE /api/admin/security/blocks/:ip` — unblocks it.

  Blocking and unblocking go to the admin log.
  """

  use DissonanceWeb, :controller

  alias Dissonance.Accounts
  alias Dissonance.Security

  def show(conn, _params) do
    snap = Security.snapshot()

    json(conn, %{
      data: %{
        status: snap.status,
        minutes:
          Enum.map(snap.minutes, fn m ->
            %{
              at: m.at,
              requests: m.requests,
              throttled: m.throttled,
              loginFailed: m.login_failed,
              blocked: m.blocked,
              refused: m.refused,
              socketRefused: m.socket_refused
            }
          end),
        topIps:
          Enum.map(snap.top_ips, fn ip ->
            %{ip: ip.ip, requests: ip.requests, bad: ip.bad, blocked: ip.blocked}
          end),
        server: %{
          memoryMb: snap.server.memory_mb,
          processes: snap.server.processes,
          runQueue: snap.server.run_queue,
          schedulers: snap.server.schedulers,
          online: snap.server.online,
          uptimeSeconds: snap.server.uptime_seconds
        },
        blocks: Enum.map(Security.blocks(), &block_json/1),
        myIp: DissonanceWeb.ClientIP.get(conn)
      }
    })
  end

  def block(conn, params) do
    admin = conn.assigns.current_user
    minutes = params["minutes"]

    with {:ok, ip} <- normalize(params["ip"]),
         :ok <- not_mine(conn, ip),
         {:ok, block} <- Security.block(ip, minutes, params["reason"] || "", admin) do
      log(conn, "security.block", %{address: ip, minutes: minutes, reason: block.reason})
      json(conn, %{data: block_json(block)})
    else
      {:error, :invalid_ip} -> error(conn, "invalid_ip")
      {:error, :private} -> error(conn, "private_ip")
      {:error, :mine} -> error(conn, "own_ip")
      {:error, :invalid_duration} -> error(conn, "invalid_duration")
    end
  end

  def unblock(conn, %{"ip" => ip}) do
    case Security.unblock(ip) do
      :ok ->
        {:ok, ip} = Security.normalize(ip)
        log(conn, "security.unblock", %{address: ip})
        send_resp(conn, :no_content, "")

      {:error, :invalid_ip} ->
        error(conn, "invalid_ip")
    end
  end

  defp normalize(ip) do
    case Security.normalize(ip) do
      {:ok, ip} -> {:ok, ip}
      :error -> {:error, :invalid_ip}
    end
  end

  # An admin can't lock themselves out by mistake.
  defp not_mine(conn, ip) do
    if Security.normalize(DissonanceWeb.ClientIP.get(conn)) == {:ok, ip},
      do: {:error, :mine},
      else: :ok
  end

  defp block_json(b) do
    %{
      ip: b.ip,
      until: b.until,
      reason: b.reason,
      blockedBy: b.blocked_by && (b.blocked_by.display_name || b.blocked_by.username),
      at: b.updated_at
    }
  end

  defp log(conn, action, metadata) do
    metadata = Map.put(metadata, :ip, DissonanceWeb.ClientIP.get(conn))
    Accounts.log_admin_action(conn.assigns.current_user, action, "ip", nil, metadata)
  end

  defp error(conn, code), do: conn |> put_status(:unprocessable_entity) |> json(%{error: code})
end
