defmodule Dissonance.SecurityTest do
  # The counters and the blocks live in shared tables.
  use Dissonance.DataCase, async: false

  alias Dissonance.Security

  setup do
    Security.reset()
    on_exit(&Security.reset/0)
  end

  test "counts per minute, and per address what each one caused" do
    for _ <- 1..3, do: Security.request("203.0.113.5")
    Security.request("198.51.100.7")
    Security.record(:login_failed, "203.0.113.5")
    Security.record(:throttled, "203.0.113.5")
    # Some limits are per person: no address.
    Security.record(:throttled)

    snap = Security.snapshot()
    now = List.last(snap.minutes)
    assert length(snap.minutes) == 60
    assert %{requests: 4, login_failed: 1, throttled: 2, blocked: 0} = now

    assert [
             %{ip: "203.0.113.5", requests: 3, bad: 2, blocked: false},
             %{ip: "198.51.100.7", requests: 1, bad: 0}
           ] = snap.top_ips

    assert snap.server.memory_mb > 0 and snap.server.processes > 0
  end

  test "the status: calm, watch when refusals pile up, attack past more of them or a flood of requests" do
    calm =
      for _ <- 1..60,
          do: %{
            requests: 50,
            throttled: 0,
            login_failed: 0,
            blocked: 0,
            refused: 0,
            socket_refused: 0
          }

    assert Security.status(calm) == "calm"

    refusals = fn n ->
      List.duplicate(
        %{
          requests: 50,
          throttled: div(n, 5),
          login_failed: 0,
          blocked: 0,
          refused: 0,
          socket_refused: 0
        },
        5
      )
    end

    assert Security.status(Enum.take(calm, 55) ++ refusals.(40)) == "watch"
    assert Security.status(Enum.take(calm, 55) ++ refusals.(400)) == "attack"

    flood =
      List.duplicate(
        %{
          requests: 2_000,
          throttled: 0,
          login_failed: 0,
          blocked: 0,
          refused: 0,
          socket_refused: 0
        },
        5
      )

    assert Security.status(Enum.take(calm, 55) ++ flood) == "attack"
    # A busy hour all along is not an attack.
    assert Security.status(List.duplicate(hd(flood), 60)) == "calm"
  end

  test "blocks an address for a while or until unblocked; written any way, it is one address" do
    refute Security.blocked?("203.0.113.5")
    assert {:ok, block} = Security.block("203.0.113.5", 60, "  tentou senha 500 vezes ", nil)
    assert block.reason == "tentou senha 500 vezes"
    assert Security.blocked?("203.0.113.5")
    assert Security.blocked?("::ffff:203.0.113.5")
    refute Security.blocked?("203.0.113.6")

    assert {:ok, _} = Security.block("2001:db8::1", nil, "", nil)
    assert Security.blocked?("2001:0db8:0000::1")
    assert [_, _] = Security.blocks()

    assert :ok = Security.unblock("203.0.113.5")
    refute Security.blocked?("203.0.113.5")
    assert [%{ip: "2001:db8::1", until: nil}] = Security.blocks()
  end

  test "refuses what would shut everyone out, or makes no sense" do
    for ip <- ["127.0.0.1", "10.0.0.2", "172.18.0.5", "192.168.1.1", "::1", "0.0.0.0"] do
      assert Security.block(ip, 60, "", nil) == {:error, :private}, ip
    end

    assert Security.block("not an ip", 60, "", nil) == {:error, :invalid_ip}
    assert Security.block("203.0.113.5", 7, "", nil) == {:error, :invalid_duration}
    assert Security.unblock("nope") == {:error, :invalid_ip}
  end
end
