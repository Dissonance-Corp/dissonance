defmodule Dissonance.SelfhostCheck do
  @moduledoc """
  What `./dissonance` asks of another instance, when the person running it agrees
  (docs/setup-wizard.md, decision 4): the address it calls from, and whether its domain can
  be reached from the internet. `DissonanceWeb.SelfhostController` answers it, on any
  instance unless `SELFHOST_CHECKS=off`.

  `reach/3` connects to an address only when the caller asked about its own: every IPv4
  address of the domain must be the caller's, and public. Then it tries two fixed things, an
  HTTPS request to `/api/health` (through `Dissonance.Federation.Http`: the address resolved
  once, the certificate checked) and a TCP connection to LiveKit's port 7881, so it can't be
  pointed at anyone else's machine, nor at any other port. LiveKit's UDP port can't be
  checked from outside this way.
  """

  alias Dissonance.Federation.Http
  alias Dissonance.LinkPreviews

  @https_port 443
  @livekit_port 7881
  @tcp_timeout 5_000

  def enabled?, do: Application.get_env(:dissonance, :selfhost_checks, true)

  @doc """
  Whether `domain` (pointing at `caller`, an address string) answers from outside.
  `{:ok, %{https: "ok" | reason, livekit: "ok" | reason}}` or `{:error, :invalid |
  :not_yours | :private_address}`. Options, for tests: `https_port`, `livekit_port`, and
  `resolve`, a function from the domain to its addresses.
  """
  def reach(domain, caller, opts \\ []) do
    with {:ok, domain} <- valid_domain(domain),
         {:ok, caller} <- parse_ip(caller),
         true <- public?(caller) || {:error, :private_address},
         ips = Keyword.get(opts, :resolve, &resolve/1).(domain),
         true <- (ips != [] and Enum.all?(ips, &(&1 == caller))) || {:error, :not_yours} do
      https_port = Keyword.get(opts, :https_port, @https_port)
      livekit_port = Keyword.get(opts, :livekit_port, @livekit_port)
      {:ok, %{https: https(domain, caller, https_port), livekit: tcp(caller, livekit_port)}}
    end
  end

  defp valid_domain(domain) when is_binary(domain) do
    domain = domain |> String.trim() |> String.downcase()

    if byte_size(domain) <= 253 and
         Regex.match?(
           ~r/\A[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+\z/,
           domain
         ),
       do: {:ok, domain},
       else: {:error, :invalid}
  end

  defp valid_domain(_), do: {:error, :invalid}

  defp parse_ip(ip) when is_binary(ip) do
    case :inet.parse_address(String.to_charlist(ip)) do
      {:ok, {_, _, _, _} = ip} -> {:ok, ip}
      _ -> {:error, :invalid}
    end
  end

  defp parse_ip(_), do: {:error, :invalid}

  # Private addresses only where federation allows them (development and tests).
  defp public?(ip), do: Dissonance.Federation.insecure_http?() or LinkPreviews.public_ip?(ip)

  defp resolve(domain) do
    case :inet.getaddrs(String.to_charlist(domain), :inet) do
      {:ok, ips} -> Enum.uniq(ips)
      _ -> []
    end
  end

  # To the caller's own address, already checked: no second look-up in between.
  defp https(domain, ip, port) do
    scheme = if Dissonance.Federation.insecure_http?(), do: "http", else: "https"
    url = "#{scheme}://#{domain}#{if port == 443, do: "", else: ":#{port}"}/api/health"

    case Http.request("GET", url, [], nil, timeout: 10_000, ip: ip) do
      {:ok, 200, _headers, _body} -> "ok"
      {:ok, status, _headers, _body} -> "http_#{status}"
      {:error, reason} -> reason(reason)
    end
  end

  defp tcp(ip, port) do
    case :gen_tcp.connect(ip, port, [:binary, active: false], @tcp_timeout) do
      {:ok, socket} ->
        :gen_tcp.close(socket)
        "ok"

      {:error, reason} ->
        reason(reason)
    end
  end

  # Short reasons the wizard explains: refused (nothing listens, or a firewall says no),
  # timeout (a firewall drops it, or the port isn't forwarded), certificate.
  defp reason(%{reason: reason}), do: reason(reason)
  defp reason(:econnrefused), do: "refused"
  defp reason(:closed), do: "refused"
  defp reason(:timeout), do: "timeout"
  defp reason(:etimedout), do: "timeout"
  defp reason({:tls_alert, _}), do: "certificate"
  defp reason(:ehostunreach), do: "unreachable"
  defp reason(:enetunreach), do: "unreachable"
  defp reason(reason) when is_atom(reason), do: Atom.to_string(reason)
  defp reason(_), do: "failed"
end
