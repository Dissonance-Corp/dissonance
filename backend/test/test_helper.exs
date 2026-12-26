# Tests tagged :redis need a reachable Redis (REDIS_URL). Without one (e.g.
# scripts/test.sh on a machine with only Postgres) they are skipped, not failed.
redis_up? =
  try do
    match?({:ok, "PONG"}, Redix.command(:redix, ["PING"]))
  catch
    :exit, _ -> false
  end

unless redis_up? do
  IO.puts("Redis unreachable (REDIS_URL): skipping tests tagged :redis")
end

Application.put_env(:dissonance, :test_redis_up?, redis_up?)
Dissonance.FakeLiveKit.setup()
ExUnit.start(exclude: if(redis_up?, do: [], else: [:redis]))
Ecto.Adapters.SQL.Sandbox.mode(Dissonance.Repo, :manual)
