defmodule DissonanceWeb.SelfhostControllerTest.Instance do
  @moduledoc "The instance being checked: its /api/health, on 127.0.0.1."
  use Plug.Router

  plug :match
  plug :dispatch

  get "/api/health" do
    send_resp(conn, 200, ~s({"status":"ok"}))
  end
end

defmodule DissonanceWeb.SelfhostControllerTest do
  @moduledoc """
  The outside checks of `./dissonance` (Dissonance.SelfhostCheck, docs/setup-wizard.md
  decision 4). The instance being checked is on 127.0.0.1: its health route on one port, and
  a TCP listener standing in for LiveKit on another. Private addresses are allowed as in
  development (`insecure_http`); one test checks the production rule.
  """
  use DissonanceWeb.ConnCase, async: false

  alias DissonanceWeb.SelfhostControllerTest.Instance

  setup do
    federation = Application.get_env(:dissonance, Dissonance.Federation)
    Application.put_env(:dissonance, Dissonance.Federation, insecure_http: true)

    {:ok, pid} =
      start_supervised({Bandit, plug: Instance, scheme: :http, ip: {127, 0, 0, 1}, port: 0})

    {:ok, {_ip, https_port}} = ThousandIsland.listener_info(pid)
    {:ok, livekit} = :gen_tcp.listen(0, [:binary, ip: {127, 0, 0, 1}, active: false])
    {:ok, livekit_port} = :inet.port(livekit)

    resolve = fn
      "mine.example" -> [{127, 0, 0, 1}]
      "theirs.example" -> [{127, 0, 0, 2}]
      "mixed.example" -> [{127, 0, 0, 1}, {127, 0, 0, 2}]
      _ -> []
    end

    Application.put_env(:dissonance, :selfhost_check_opts,
      https_port: https_port,
      livekit_port: livekit_port,
      resolve: resolve
    )

    on_exit(fn ->
      Application.put_env(:dissonance, Dissonance.Federation, federation)
      Application.delete_env(:dissonance, :selfhost_check_opts)
      Application.delete_env(:dissonance, :selfhost_checks)
    end)

    %{livekit: livekit}
  end

  defp reach(conn, domain), do: post(conn, "/api/selfhost/reach", %{domain: domain})

  test "the caller's own address", %{conn: conn} do
    assert conn |> get("/api/selfhost/ip") |> json_response(200) == %{"ip" => "127.0.0.1"}
  end

  test "a domain pointing at the caller answers on HTTPS and on LiveKit's port", ctx do
    assert ctx.conn |> reach("mine.example") |> json_response(200) ==
             %{"https" => "ok", "livekit" => "ok"}

    # Nothing listening any more: refused, said plainly.
    :gen_tcp.close(ctx.livekit)

    assert %{"https" => "ok", "livekit" => "refused"} =
             build_conn() |> reach("MINE.example") |> json_response(200)
  end

  test "only a domain that points at the caller alone is tried", %{conn: conn} do
    for domain <- ["theirs.example", "mixed.example", "nowhere.example"] do
      assert build_conn() |> reach(domain) |> json_response(422) == %{"error" => "not_yours"},
             domain
    end

    for domain <- ["", "not a domain", "localhost", nil] do
      assert build_conn() |> reach(domain) |> json_response(422) == %{"error" => "invalid"}
    end

    _ = conn
  end

  test "in production, a private caller is refused", %{conn: conn} do
    Application.put_env(:dissonance, Dissonance.Federation, insecure_http: false)

    assert conn |> reach("mine.example") |> json_response(422) ==
             %{"error" => "private_address"}
  end

  test "SELFHOST_CHECKS=off: no route answers", %{conn: conn} do
    Application.put_env(:dissonance, :selfhost_checks, false)
    assert conn |> get("/api/selfhost/ip") |> json_response(404)
    assert build_conn() |> reach("mine.example") |> json_response(404)
  end

  test "limited per address" do
    before = Application.get_env(:dissonance, Dissonance.RateLimit, [])
    Application.put_env(:dissonance, Dissonance.RateLimit, selfhost_check: {2, 60_000})
    on_exit(fn -> Application.put_env(:dissonance, Dissonance.RateLimit, before) end)
    caller = fn -> %{build_conn() | remote_ip: {127, 0, 0, 9}} end

    assert caller.() |> get("/api/selfhost/ip") |> json_response(200)
    assert caller.() |> get("/api/selfhost/ip") |> json_response(200)

    assert caller.() |> get("/api/selfhost/ip") |> json_response(429) == %{
             "error" => "rate_limited"
           }
  end
end
