defmodule DissonanceWeb.AdminSecurityControllerTest do
  # The counters and the blocks live in shared tables.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query, only: [from: 2]

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.Security

  defp insert_user(name, attrs \\ %{}) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(
      Map.merge(
        %{email: "sec_#{n}@example.com", google_sub: "sec_sub_#{n}", display_name: name},
        attrs
      )
    )
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  # A request coming from another address (the tests' own is 127.0.0.1).
  defp at_ip(conn, ip), do: %{conn | remote_ip: ip}

  setup do
    Security.reset()
    on_exit(&Security.reset/0)
    %{admin: insert_user("Admin", %{role: "admin"}), member: insert_user("Membro")}
  end

  test "only admins see it", %{conn: conn, member: member} do
    assert conn |> as(member) |> get("/api/admin/security") |> json_response(403)

    assert conn
           |> as(member)
           |> post("/api/admin/security/blocks", %{ip: "203.0.113.5", minutes: 60})
           |> json_response(403)
  end

  test "shows the hour, who caused trouble, the server and the blocks", %{
    conn: conn,
    admin: admin
  } do
    # A wrong password from an address on the internet.
    conn
    |> at_ip({203, 0, 113, 5})
    |> post("/auth/password/login", %{username: "ninguem", password: "errada"})

    data =
      conn |> as(admin) |> get("/api/admin/security") |> json_response(200) |> Map.fetch!("data")

    assert data["status"] in ["calm", "watch", "attack"]
    assert length(data["minutes"]) == 60
    assert List.last(data["minutes"])["loginFailed"] >= 1

    assert %{"ip" => "203.0.113.5", "bad" => bad} =
             Enum.find(data["topIps"], &(&1["ip"] == "203.0.113.5"))

    assert bad >= 1
    assert data["server"]["memoryMb"] > 0
    assert data["blocks"] == []
    assert data["myIp"] == "127.0.0.1"
  end

  test "blocking refuses every request from that address, until unblocked; both are logged", %{
    conn: conn,
    admin: admin
  } do
    body =
      conn
      |> as(admin)
      |> post("/api/admin/security/blocks", %{
        ip: "203.0.113.5",
        minutes: 1440,
        reason: "força bruta"
      })
      |> json_response(200)

    assert %{"ip" => "203.0.113.5", "reason" => "força bruta", "blockedBy" => "Admin"} =
             body["data"]

    assert conn |> at_ip({203, 0, 113, 5}) |> get("/api/health") |> json_response(403) == %{
             "error" => "blocked"
           }

    assert conn |> at_ip({203, 0, 113, 6}) |> get("/api/health") |> response(200)

    data =
      conn |> as(admin) |> get("/api/admin/security") |> json_response(200) |> Map.fetch!("data")

    assert [%{"ip" => "203.0.113.5"}] = data["blocks"]
    assert List.last(data["minutes"])["blocked"] == 1

    assert conn |> as(admin) |> delete("/api/admin/security/blocks/203.0.113.5") |> response(204)
    assert conn |> at_ip({203, 0, 113, 5}) |> get("/api/health") |> response(200)

    actions =
      Repo.all(
        from l in Accounts.AdminLog,
          where: l.actor_id == ^admin.id,
          order_by: l.inserted_at,
          select: {l.action, l.metadata}
      )

    assert [
             {"security.block", %{"address" => "203.0.113.5", "minutes" => 1440}},
             {"security.unblock", %{"address" => "203.0.113.5"}}
           ] = actions
  end

  test "an admin can't block their own address, the proxy's, or nonsense", %{
    conn: conn,
    admin: admin
  } do
    mine =
      conn
      |> at_ip({203, 0, 113, 9})
      |> as(admin)
      |> post("/api/admin/security/blocks", %{ip: "203.0.113.9", minutes: 60})

    assert json_response(mine, 422) == %{"error" => "own_ip"}

    for {ip, error} <- [{"172.18.0.5", "private_ip"}, {"abc", "invalid_ip"}] do
      assert conn
             |> as(admin)
             |> post("/api/admin/security/blocks", %{ip: ip, minutes: 60})
             |> json_response(422) == %{"error" => error}
    end

    assert conn
           |> as(admin)
           |> post("/api/admin/security/blocks", %{ip: "203.0.113.5", minutes: 5})
           |> json_response(422) == %{"error" => "invalid_duration"}
  end
end
