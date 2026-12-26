defmodule DissonanceWeb.WowStatusControllerTest do
  # Not async: the HTTP stub comes from the application env.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "ws_#{n}@example.com",
      google_sub: "ws_sub_#{n}",
      display_name: "WS #{n}"
    })
    |> Repo.insert!()
  end

  defp authed(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup do
    Application.put_env(:dissonance, :wow_status_http,
      plug: {Req.Test, Dissonance.WowForeverStatus}
    )

    Redix.command(:redix, ["DEL", "wowstatus:forever"])

    on_exit(fn ->
      Application.delete_env(:dissonance, :wow_status_http)
      Redix.command(:redix, ["DEL", "wowstatus:forever"])
    end)

    :ok
  end

  test "keeps only the known fields", %{conn: conn} do
    Req.Test.stub(Dissonance.WowForeverStatus, fn conn ->
      Req.Test.json(conn, %{
        "status" => "online",
        "statusMessage" => "<b>ignored</b>",
        "checkedAt" => "2026-12-08T15:33:51.226Z",
        "rulesets" => [
          %{"id" => "pvp", "name" => "PvP", "status" => "exploding"},
          %{"id" => "normal", "name" => "Normal", "status" => "online", "extra" => 1},
          %{"id" => "nameless"}
        ],
        "officialTrackerUrl" => "https://evil.example.com"
      })
    end)

    conn = conn |> authed(insert_user()) |> get("/api/wow/forever-status")

    assert json_response(conn, 200)["data"] == %{
             "status" => "online",
             "checkedAt" => "2026-12-08T15:33:51Z",
             "rulesets" => [
               %{"id" => "normal", "name" => "Normal", "status" => "online"},
               %{"id" => "pvp", "name" => "PvP", "status" => "unknown"}
             ],
             "trackerUrl" => "https://worldofwarcraft.blizzard.com/en-us/forever/us/server-status"
           }
  end

  test "502 when the tracker fails", %{conn: conn} do
    Req.Test.stub(Dissonance.WowForeverStatus, fn conn ->
      Plug.Conn.send_resp(conn, 500, "boom")
    end)

    conn = conn |> authed(insert_user()) |> get("/api/wow/forever-status")
    assert json_response(conn, 502)
  end

  test "needs a session", %{conn: conn} do
    assert conn |> get("/api/wow/forever-status") |> response(401)
  end

  test "the preference is saved and returned", %{conn: conn} do
    user = insert_user()
    refute user.show_wow_status

    conn = conn |> authed(user) |> patch("/api/me", %{"showWowStatus" => true})
    assert json_response(conn, 200)["data"]["showWowStatus"] == true
  end
end
