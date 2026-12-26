defmodule Dissonance.Security do
  @moduledoc """
  What the admin panel's "Ataques" tab shows, and the addresses an admin blocked.

  ## What is counted

  Per minute, for the last hour, in memory (`record/2`, `request/1`):

  - `:requests`: every request that reached the backend (`DissonanceWeb.SecurityPlug`).
  - `:throttled`: refused by a limit (sign-in attempts per address or per account, the
    per-user limits of `Dissonance.RateLimit`).
  - `:login_failed`: a wrong password or a wrong sign-in code.
  - `:blocked`: refused because the address is blocked here (`block/4`).
  - `:refused`: a body too big for its route, a write started by another site's page.
  - `:socket_refused`: a socket that tried to open without a valid session.

  And per address, for the last 15 minutes: how many requests and how many of the events
  above it caused. Under a flood of new addresses the per-address table stops growing at
  `@max_ips_per_minute` a minute; the minute's totals keep counting.

  Nothing of this is stored: a restart starts the counts again. It runs on one backend; with
  several, each would count its own share.

  ## What it can't see

  A flood that fills the server's connection (a volumetric DDoS) never reaches the backend:
  only a protection in front of it (Cloudflare, the hosting provider) stops that. What reaches
  the backend through the proxy is what is counted here.

  ## Blocks

  An admin blocks an address for a while or until unblocked (`block/4`, kept in Postgres and
  in memory). Every request from it is refused with 403 before anything else runs
  (`DissonanceWeb.SecurityPlug`), and so are its sockets. Loopback and private addresses can't
  be blocked: the proxy is one, and blocking it would shut everyone out.
  """

  use GenServer

  import Ecto.Query, warn: false

  alias Dissonance.Repo
  alias Dissonance.Security.IpBlock

  @kinds [:requests, :throttled, :login_failed, :blocked, :refused, :socket_refused]
  @bad [:throttled, :login_failed, :blocked, :refused, :socket_refused]
  @minutes_kept 60
  @ip_minutes_kept 15
  @top_window 10
  @top_count 20
  @max_ips_per_minute 20_000

  # The tab's status, from the last 5 minutes: "attack" or "watch" past these.
  @attack_bad 300
  @watch_bad 30
  @attack_requests 600
  @watch_requests 300

  @events :security_events
  @ips :security_ips
  @ip_count :security_ip_count
  @blocks :security_blocks

  @doc "How long a block may last, in minutes; nil is until unblocked."
  def block_durations, do: [60, 1440, 10_080, nil]

  def start_link(_opts), do: GenServer.start_link(__MODULE__, nil, name: __MODULE__)

  # ---------------------------------------------------------------------------
  # Counting (called on every request: cheap, and never raises)
  # ---------------------------------------------------------------------------

  @doc "A request from `ip` reached the backend."
  def request(ip) do
    minute = minute()
    bump(@events, {minute, :requests})
    if is_binary(ip), do: bump_ip(minute, ip, 1, 0)
    :ok
  rescue
    ArgumentError -> :ok
  end

  @doc "Something refused or failed (`kind`), caused by `ip` when it is known."
  def record(kind, ip \\ nil) when kind in @bad do
    minute = minute()
    bump(@events, {minute, kind})
    if is_binary(ip), do: bump_ip(minute, ip, 0, 1)
    :ok
  rescue
    ArgumentError -> :ok
  end

  defp bump(table, key), do: :ets.update_counter(table, key, {2, 1}, {key, 0})

  defp bump_ip(minute, ip, requests, bad) do
    key = {minute, ip}

    if :ets.member(@ips, key) or new_ip?(minute) do
      :ets.update_counter(@ips, key, [{2, requests}, {3, bad}], {key, 0, 0})
    end
  end

  defp new_ip?(minute),
    do: :ets.update_counter(@ip_count, minute, {2, 1}, {minute, 0}) <= @max_ips_per_minute

  defp minute, do: div(System.system_time(:second), 60)

  # ---------------------------------------------------------------------------
  # Blocks
  # ---------------------------------------------------------------------------

  @doc "Whether requests from `ip` are refused now."
  def blocked?(ip) when is_binary(ip) do
    if :ets.info(@blocks, :size) == 0 do
      false
    else
      case normalize(ip) do
        {:ok, ip} -> active?(:ets.lookup(@blocks, ip))
        :error -> false
      end
    end
  rescue
    ArgumentError -> false
  end

  def blocked?(_ip), do: false

  defp active?([{_ip, :infinity}]), do: true
  defp active?([{_ip, until}]), do: until > System.system_time(:second)
  defp active?([]), do: false

  @doc """
  Blocks `ip` for `minutes` (one of `block_durations/0`; nil is until unblocked), by `admin`.
  `{:ok, block}` or `{:error, :invalid_ip | :private | :invalid_duration}`.
  """
  def block(ip, minutes, reason, admin) do
    with {:ok, ip} <- tagged(normalize(ip)),
         :ok <- public(ip),
         :ok <- duration(minutes) do
      until =
        minutes &&
          DateTime.utc_now() |> DateTime.add(minutes * 60, :second) |> DateTime.truncate(:second)

      reason = reason |> to_string() |> String.trim() |> String.slice(0, 200)

      {:ok, block} =
        %IpBlock{}
        |> IpBlock.changeset(%{
          ip: ip,
          until: until,
          reason: reason,
          blocked_by_id: admin && admin.id
        })
        |> Repo.insert(
          on_conflict: {:replace, [:until, :reason, :blocked_by_id, :updated_at]},
          conflict_target: :ip,
          returning: true
        )

      :ets.insert(@blocks, {ip, cache_until(until)})
      {:ok, Repo.preload(block, :blocked_by)}
    end
  end

  @doc "Unblocks `ip`. `:ok` (also when it wasn't blocked) or `{:error, :invalid_ip}`."
  def unblock(ip) do
    with {:ok, ip} <- tagged(normalize(ip)) do
      Repo.delete_all(from b in IpBlock, where: b.ip == ^ip)
      :ets.delete(@blocks, ip)
      :ok
    end
  end

  @doc "The blocks in force, newest first, with who made each one."
  def blocks do
    now = DateTime.utc_now()

    Repo.all(
      from b in IpBlock,
        where: is_nil(b.until) or b.until > ^now,
        order_by: [desc: b.updated_at],
        preload: :blocked_by
    )
  end

  @doc "`ip` written one way only (so `::ffff:1.2.3.4` and `1.2.3.4` are one address)."
  def normalize(ip) when is_binary(ip) do
    case :inet.parse_strict_address(String.to_charlist(String.trim(ip))) do
      {:ok, {0, 0, 0, 0, 0, 0xFFFF, hi, lo}} ->
        {:ok, to_string(:inet.ntoa({div(hi, 256), rem(hi, 256), div(lo, 256), rem(lo, 256)}))}

      {:ok, tuple} ->
        {:ok, to_string(:inet.ntoa(tuple))}

      {:error, _} ->
        :error
    end
  end

  def normalize(_ip), do: :error

  defp tagged({:ok, ip}), do: {:ok, ip}
  defp tagged(:error), do: {:error, :invalid_ip}

  defp public(ip) do
    {:ok, tuple} = :inet.parse_strict_address(String.to_charlist(ip))

    if DissonanceWeb.ClientIP.private?(tuple) or
         tuple in [{0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0, 0}],
       do: {:error, :private},
       else: :ok
  end

  defp duration(minutes) do
    if minutes in block_durations(), do: :ok, else: {:error, :invalid_duration}
  end

  defp cache_until(nil), do: :infinity
  defp cache_until(%DateTime{} = until), do: DateTime.to_unix(until)

  # ---------------------------------------------------------------------------
  # What the tab shows
  # ---------------------------------------------------------------------------

  @doc """
  The last hour minute by minute, the addresses that caused the most trouble in the last 10
  minutes, the status of the last 5 and how the backend is doing.
  """
  def snapshot do
    now = minute()

    minutes =
      for m <- (now - @minutes_kept + 1)..now do
        Map.new(@kinds, fn kind -> {kind, count(m, kind)} end) |> Map.put(:at, m * 60)
      end

    %{
      minutes: minutes,
      top_ips: top_ips(now - @top_window + 1),
      status: status(minutes),
      server: server()
    }
  end

  defp count(minute, kind) do
    case :ets.lookup(@events, {minute, kind}) do
      [{_, n}] -> n
      [] -> 0
    end
  rescue
    ArgumentError -> 0
  end

  defp top_ips(since) do
    @ips
    |> :ets.select([
      {{{:"$1", :"$2"}, :"$3", :"$4"}, [{:>=, :"$1", since}], [{{:"$2", :"$3", :"$4"}}]}
    ])
    |> Enum.reduce(%{}, fn {ip, r, b}, acc ->
      Map.update(acc, ip, {r, b}, fn {r0, b0} -> {r0 + r, b0 + b} end)
    end)
    |> Enum.map(fn {ip, {r, b}} -> %{ip: ip, requests: r, bad: b, blocked: blocked?(ip)} end)
    |> Enum.sort_by(&{-&1.bad, -&1.requests})
    |> Enum.take(@top_count)
  rescue
    ArgumentError -> []
  end

  @doc false
  # "attack", "watch" or "calm", from the last 5 minutes against the hour before them.
  def status(minutes) do
    {before, last} = Enum.split(minutes, -5)
    bad = last |> Enum.map(fn m -> Enum.sum(Enum.map(@bad, &Map.get(m, &1, 0))) end) |> Enum.sum()
    requests = div(last |> Enum.map(& &1.requests) |> Enum.sum(), max(length(last), 1))
    usual = before |> Enum.map(& &1.requests) |> median()

    cond do
      bad >= @attack_bad or (requests >= @attack_requests and requests >= 8 * max(usual, 1)) ->
        "attack"

      bad >= @watch_bad or (requests >= @watch_requests and requests >= 4 * max(usual, 1)) ->
        "watch"

      true ->
        "calm"
    end
  end

  defp median([]), do: 0

  defp median(list) do
    sorted = Enum.sort(list)
    Enum.at(sorted, div(length(sorted), 2))
  end

  defp server do
    {uptime_ms, _} = :erlang.statistics(:wall_clock)

    %{
      memory_mb: div(:erlang.memory(:total), 1_048_576),
      processes: :erlang.system_info(:process_count),
      run_queue: :erlang.statistics(:total_run_queue_lengths),
      schedulers: :erlang.system_info(:schedulers_online),
      online: online(),
      uptime_seconds: div(uptime_ms, 1000)
    }
  end

  defp online do
    "presence:global" |> DissonanceWeb.Presence.list() |> map_size()
  rescue
    _ -> 0
  end

  @doc false
  # Tests only: every count back to zero, and no blocks in memory.
  def reset do
    for table <- [@events, @ips, @ip_count, @blocks], do: :ets.delete_all_objects(table)
    :ok
  end

  # ---------------------------------------------------------------------------
  # Server
  # ---------------------------------------------------------------------------

  @impl true
  def init(nil) do
    for table <- [@events, @ips, @ip_count, @blocks] do
      :ets.new(table, [
        :set,
        :named_table,
        :public,
        read_concurrency: true,
        write_concurrency: true
      ])
    end

    send(self(), :load_blocks)
    schedule_sweep()
    {:ok, nil}
  end

  @impl true
  def handle_info(:load_blocks, state) do
    load_blocks()
    {:noreply, state}
  end

  def handle_info(:sweep, state) do
    sweep()
    schedule_sweep()
    {:noreply, state}
  end

  defp load_blocks do
    for b <- blocks(), do: :ets.insert(@blocks, {b.ip, cache_until(b.until)})
    :ok
  rescue
    # No database yet (a test's sandbox, a backend starting before Postgres): none.
    _ -> :ok
  end

  defp schedule_sweep, do: Process.send_after(self(), :sweep, 60_000)

  defp sweep do
    now = minute()
    old = now - @minutes_kept
    old_ips = now - @ip_minutes_kept
    :ets.select_delete(@events, [{{{:"$1", :_}, :_}, [{:<, :"$1", old}], [true]}])
    :ets.select_delete(@ips, [{{{:"$1", :_}, :_, :_}, [{:<, :"$1", old_ips}], [true]}])
    :ets.select_delete(@ip_count, [{{:"$1", :_}, [{:<, :"$1", old_ips}], [true]}])
    unix = System.system_time(:second)

    :ets.select_delete(@blocks, [{{:_, :"$1"}, [{:is_integer, :"$1"}, {:<, :"$1", unix}], [true]}])
  end
end
