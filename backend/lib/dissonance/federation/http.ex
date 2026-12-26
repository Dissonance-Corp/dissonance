defmodule Dissonance.Federation.Http do
  @moduledoc """
  The only way this instance calls another one, with the guards link previews use against
  requests to private networks (`Dissonance.LinkPreviews`, docs/security.md section 4):

    * the name is resolved once and every address must be public (no loopback, private
      networks, link-local, CGNAT, cloud metadata…); the connection goes to the address that
      was checked, with the real name only in `Host` and TLS, so DNS can't change the answer
      in between;
    * redirects are not followed;
    * 10 seconds in all, and at most 1 MB of answer; a file (`download/5`) goes to disk, with
      its own limits.

  In development (`insecure_http`), private addresses are allowed, so two backends on one
  machine can talk.
  """

  alias Dissonance.LinkPreviews

  @timeout 10_000
  @max_body 1_048_576

  @doc """
  `method` (`"GET"`/`"POST"`) to `url`, with `headers` and an optional JSON `body` (already
  encoded). `{:ok, status, headers, body}` or `{:error, reason}`. Option `:timeout` (ms) for a
  request that waits on more than an answer (the hub fetching a message's files); `:ip`, an
  address already checked to connect to instead of resolving the name again (still refused
  when private), with the name in `Host` and TLS as always.
  """
  def request(method, url, headers, body \\ nil, opts \\ []) do
    timeout = Keyword.get(opts, :timeout, config(:timeout, @timeout))
    sink = %{max: @max_body, file: nil, ip: Keyword.get(opts, :ip)}
    run(method, url, headers, body, timeout, sink)
  end

  @doc """
  GET `url` into the file `dest`: at most `max_bytes`, within `timeout` ms. `{:ok, size}` on
  a 200; otherwise `{:error, reason}` and the file is removed.
  """
  def download(url, headers, dest, max_bytes, timeout) do
    {:ok, io} = File.open(dest, [:write, :binary, :raw])

    result =
      try do
        run("GET", url, headers, nil, timeout, %{max: max_bytes, file: io, ip: nil})
      after
        File.close(io)
      end

    case result do
      {:ok, 200, _headers, size} ->
        {:ok, size}

      other ->
        File.rm(dest)
        if match?({:ok, _, _, _}, other), do: {:error, {:status, elem(other, 1)}}, else: other
    end
  end

  defp run(method, url, headers, body, timeout, sink) do
    deadline = System.monotonic_time(:millisecond) + timeout

    with %URI{scheme: scheme, host: host} = uri
         when scheme in ["http", "https"] and is_binary(host) and host != "" <- URI.parse(url),
         true <-
           (scheme == "https" or Dissonance.Federation.insecure_http?()) || {:error, :insecure},
         {:ok, ip} <- if(sink.ip, do: pinned(sink.ip), else: resolve(host)) do
      send_request(method, uri, ip, headers, body, deadline, sink)
    else
      {:error, _} = error -> error
      _ -> {:error, :bad_url}
    end
  end

  defp resolve(host) do
    charlist = String.to_charlist(host)

    ips =
      case :inet.parse_address(charlist) do
        {:ok, ip} -> [ip]
        _ -> resolved(charlist, :inet) ++ resolved(charlist, :inet6)
      end

    cond do
      ips == [] -> {:error, :nxdomain}
      Dissonance.Federation.insecure_http?() -> {:ok, hd(ips)}
      Enum.all?(ips, &LinkPreviews.public_ip?/1) -> {:ok, hd(ips)}
      true -> {:error, :private_address}
    end
  end

  defp pinned(ip) do
    if Dissonance.Federation.insecure_http?() or LinkPreviews.public_ip?(ip),
      do: {:ok, ip},
      else: {:error, :private_address}
  end

  defp resolved(host, family) do
    case :inet.getaddrs(host, family) do
      {:ok, ips} -> ips
      _ -> []
    end
  end

  defp send_request(method, uri, ip, headers, body, deadline, sink) do
    path = (uri.path || "/") <> if(uri.query, do: "?" <> uri.query, else: "")

    host_header =
      if uri.port in [nil, URI.default_port(uri.scheme)],
        do: uri.host,
        else: "#{uri.host}:#{uri.port}"

    headers =
      [
        {"host", host_header},
        {"user-agent", "Dissonance-Federation/1"},
        {"accept", "application/json"}
      ] ++
        if(body, do: [{"content-type", "application/json"}], else: []) ++ headers

    opts = [
      hostname: uri.host,
      mode: :passive,
      protocols: [:http1],
      transport_opts: [timeout: left(deadline)]
    ]

    with {:ok, conn} <-
           Mint.HTTP.connect(
             String.to_existing_atom(uri.scheme),
             ip |> :inet.ntoa() |> to_string(),
             uri.port,
             opts
           ),
         {:ok, conn, ref} <- Mint.HTTP.request(conn, method, path, headers, body) do
      acc = Map.merge(sink, %{status: nil, headers: [], body: [], size: 0})
      receive_response(conn, ref, deadline, acc)
    else
      {:error, _conn, reason} -> {:error, reason}
      {:error, reason} -> {:error, reason}
    end
  end

  defp receive_response(conn, ref, deadline, acc) do
    case Mint.HTTP.recv(conn, 0, max(left(deadline), 1)) do
      {:ok, conn, responses} ->
        acc = Enum.reduce(responses, acc, &collect(&1, ref, &2))

        cond do
          acc.size > acc.max ->
            Mint.HTTP.close(conn)
            {:error, :too_large}

          acc[:done] == true and acc.file != nil ->
            Mint.HTTP.close(conn)
            {:ok, acc.status, acc.headers, acc.size}

          acc[:done] == true ->
            Mint.HTTP.close(conn)
            {:ok, acc.status, acc.headers, acc.body |> Enum.reverse() |> IO.iodata_to_binary()}

          left(deadline) <= 0 ->
            Mint.HTTP.close(conn)
            {:error, :timeout}

          true ->
            receive_response(conn, ref, deadline, acc)
        end

      {:error, conn, reason, _} ->
        Mint.HTTP.close(conn)
        {:error, reason}
    end
  end

  defp collect({:status, ref, s}, ref, acc), do: %{acc | status: s}
  defp collect({:headers, ref, h}, ref, acc), do: %{acc | headers: acc.headers ++ h}

  # A download goes to its file as it arrives (only a 200's body: an error is a small answer).
  defp collect({:data, ref, d}, ref, %{file: io, status: 200} = acc) when io != nil do
    if acc.size + byte_size(d) <= acc.max, do: :ok = :file.write(io, d)
    %{acc | size: acc.size + byte_size(d)}
  end

  defp collect({:data, ref, d}, ref, acc),
    do: %{acc | body: [d | acc.body], size: acc.size + byte_size(d)}

  defp collect({:done, ref}, ref, acc), do: Map.put(acc, :done, true)
  defp collect(_, _, acc), do: acc

  defp left(deadline), do: deadline - System.monotonic_time(:millisecond)

  defp config(key, default), do: Dissonance.Federation.config(key, default)
end
