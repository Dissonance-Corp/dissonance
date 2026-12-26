defmodule Dissonance.RateLimit.Storage do
  @moduledoc """
  `PlugAttack.Storage` kept in Redis, so the counters survive a backend restart and are
  shared by every backend instance. If Redis can't be reached, the same call falls back
  to a local ETS table (the old behaviour) instead of failing the request.

  `opts` is the name of that ETS table. Keys are hashed, so any term works as a key.
  The test configuration turns Redis off (`config :dissonance, Dissonance.RateLimit,
  redis: false`): counters there would outlive a test run.
  """
  @behaviour PlugAttack.Storage

  require Logger
  alias PlugAttack.Storage.Ets

  @conn :redix

  def child_spec(name), do: Ets.child_spec(name: name, clean_period: 60_000)

  @impl true
  def increment(ets, key, inc, expires_at) do
    redis(
      [
        ["INCRBY", rkey(key), Integer.to_string(inc)],
        ["PEXPIRE", rkey(key), ttl(expires_at)]
      ],
      fn [count, _] -> count end,
      fn -> Ets.increment(ets, key, inc, expires_at) end
    )
  end

  @impl true
  def write_sliding_counter(ets, key, now, expires_at) do
    member = "#{now}-#{System.unique_integer([:positive])}"

    redis(
      [
        ["ZADD", rkey(key), Integer.to_string(expires_at), member],
        ["PEXPIRE", rkey(key), ttl(expires_at)]
      ],
      fn _ -> :ok end,
      fn -> Ets.write_sliding_counter(ets, key, now, expires_at) end
    )
  end

  @impl true
  def read_sliding_counter(ets, key, now) do
    # Each entry's score is when it expires: count the ones still alive.
    redis(
      [["ZCOUNT", rkey(key), "(#{now}", "+inf"]],
      fn [count] -> count end,
      fn -> Ets.read_sliding_counter(ets, key, now) end
    )
  end

  @impl true
  def write(ets, key, value, expires_at) do
    redis(
      [["SET", rkey(key), :erlang.term_to_binary(value), "PX", ttl(expires_at)]],
      fn _ -> :ok end,
      fn -> Ets.write(ets, key, value, expires_at) end
    )
  end

  @impl true
  def read(ets, key, now) do
    redis(
      [["GET", rkey(key)]],
      fn
        [nil] -> :error
        [bin] -> {:ok, :erlang.binary_to_term(bin, [:safe])}
      end,
      fn -> Ets.read(ets, key, now) end
    )
  end

  defp redis(commands, on_ok, fallback) do
    if redis?() do
      case Redix.pipeline(@conn, commands) do
        {:ok, results} ->
          if Enum.any?(results, &match?(%Redix.Error{}, &1)) do
            Logger.warning("[RateLimit] Redis refused #{inspect(results)}; using local counters")
            fallback.()
          else
            on_ok.(results)
          end

        {:error, reason} ->
          Logger.warning("[RateLimit] Redis unavailable (#{inspect(reason)}); using local counters")
          fallback.()
      end
    else
      fallback.()
    end
  catch
    # Redix not started (e.g. a one-off script): same as unavailable.
    :exit, reason ->
      Logger.warning("[RateLimit] Redis unavailable (#{inspect(reason)}); using local counters")
      fallback.()
  end

  defp redis?,
    do: :dissonance |> Application.get_env(Dissonance.RateLimit, []) |> Keyword.get(:redis, true)

  defp rkey(key),
    do: "rl:" <> Base.url_encode64(:crypto.hash(:sha256, :erlang.term_to_binary(key)), padding: false)

  defp ttl(expires_at),
    do: Integer.to_string(max(expires_at - System.system_time(:millisecond), 1))
end
