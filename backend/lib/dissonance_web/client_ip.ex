defmodule DissonanceWeb.ClientIP do
  @moduledoc """
  The visitor's address, for the per-IP limits (`AuthRateLimit`) and the IP saved with each
  session.

  In production every request reaches the backend through the web container's Caddy
  (`frontend/Caddyfile`), so `conn.remote_ip` is that container for everyone. With
  `TRUST_PROXY=true` (`compose.prod.yaml`) the address comes from `X-Forwarded-For`: its
  LAST entry, the one our own proxy wrote (it sets the header to the client it saw).
  Earlier entries come from the client and can be forged. Without `TRUST_PROXY` the header
  is ignored, or anyone could pick their own address and dodge the limits.

  Even with `TRUST_PROXY`, the header counts only when the request itself comes from a
  loopback or private address (the proxy's container or the host). A request that reaches
  the backend's port straight from the internet (`PUBLISH_IP` left at `0.0.0.0`) is not
  from our proxy, and its header would let it choose its own address.
  """

  import Plug.Conn

  def get(conn) do
    forwarded =
      trust_proxy?() and private?(conn.remote_ip) &&
        conn |> get_req_header("x-forwarded-for") |> List.last()

    case forwarded do
      ip when is_binary(ip) and ip != "" ->
        ip |> String.split(",") |> List.last() |> String.trim()

      _ ->
        conn.remote_ip |> :inet.ntoa() |> to_string()
    end
  end

  @doc """
  The same for a socket, from its `connect_info` (`:peer_data` and `:x_headers`, see Endpoint);
  nil when they are missing.
  """
  def from_socket(%{peer_data: %{address: address}} = info) do
    forwarded =
      (trust_proxy?() and private?(address)) &&
        info
        |> Map.get(:x_headers, [])
        |> Enum.filter(fn {k, _} -> String.downcase(k) == "x-forwarded-for" end)
        |> List.last()

    case forwarded do
      {_, ip} when is_binary(ip) and ip != "" ->
        ip |> String.split(",") |> List.last() |> String.trim()

      _ ->
        address |> :inet.ntoa() |> to_string()
    end
  end

  def from_socket(_info), do: nil

  defp trust_proxy?, do: System.get_env("TRUST_PROXY") in ["1", "true"]

  @doc """
  Whether `ip` is loopback or a private network address, where our own proxy can be:
  127.0.0.0/8, 10.0.0.0/8, 172.16.0.0/12 (Docker), 192.168.0.0/16, ::1, fc00::/7, and
  IPv4 addresses written as IPv6 (`::ffff:a.b.c.d`).
  """
  def private?({127, _, _, _}), do: true
  def private?({10, _, _, _}), do: true
  def private?({172, b, _, _}) when b in 16..31, do: true
  def private?({192, 168, _, _}), do: true
  def private?({0, 0, 0, 0, 0, 0, 0, 1}), do: true
  def private?({a, _, _, _, _, _, _, _}) when a in 0xFC00..0xFDFF, do: true

  def private?({0, 0, 0, 0, 0, 0xFFFF, hi, lo}),
    do: private?({div(hi, 256), rem(hi, 256), div(lo, 256), rem(lo, 256)})

  def private?(_), do: false
end
