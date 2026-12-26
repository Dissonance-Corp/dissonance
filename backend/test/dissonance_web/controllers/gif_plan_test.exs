defmodule DissonanceWeb.GifPlanTest do
  @moduledoc """
  GIF searches per day where hosting is charged (docs/hosting-plans.md). The limit follows
  the person: it comes from the plans of the servers they are in.
  """

  # Not async: the provider comes from process-wide env vars, and billing is turned on for
  # the whole application.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{Plans, Servers}
  alias Dissonance.Plans.Plan

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "gifplan_#{n}@example.com",
      google_sub: "gifplan_sub_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp billing(on?) do
    before = Application.get_env(:dissonance, Plans)
    Application.put_env(:dissonance, Plans, billing: on?)

    on_exit(fn ->
      if before,
        do: Application.put_env(:dissonance, Plans, before),
        else: Application.delete_env(:dissonance, Plans)
    end)
  end

  defp per_day(count) do
    plan = Repo.get!(Plan, "free")

    plan
    |> Ecto.Changeset.change(limits: Map.put(plan.limits, "gif_searches_per_day", count))
    |> Repo.update!()
  end

  defp redis_up?, do: match?({:ok, "PONG"}, Redix.command(:redix, ["PING"]))

  defp page do
    %{
      "result" => true,
      "data" => %{
        "data" => [
          %{
            "id" => 42,
            "title" => "Oi",
            "type" => "gif",
            "file" => %{
              "md" => %{
                "gif" => %{
                  "url" => "https://static.klipy.com/ii/a/md.gif",
                  "width" => 498,
                  "height" => 280
                }
              }
            }
          }
        ],
        "has_next" => true
      }
    }
  end

  defp search(conn, user, query), do: conn |> as(user) |> get("/api/gifs/search", %{q: query})

  defp status(conn, user),
    do:
      conn
      |> as(user)
      |> get(~p"/api/gifs/status")
      |> json_response(200)
      |> get_in(["data", "dailySearches"])

  setup do
    for v <- ~w(GIF_PROVIDER GIPHY_API_KEY KLIPY_API_URL), do: System.delete_env(v)
    System.put_env("KLIPY_API_KEY", "k-test")
    Application.put_env(:dissonance, :gifs_http, plug: {Req.Test, Dissonance.Gifs})

    # A cold cache and no searches counted from another test.
    case Redix.command(:redix, ["KEYS", "gifs:*"]) do
      {:ok, [_ | _] = keys} -> Redix.command(:redix, ["DEL" | keys])
      _ -> :ok
    end

    me = self()

    Req.Test.stub(Dissonance.Gifs, fn conn ->
      send(me, {:provider, conn.request_path})
      Req.Test.json(conn, page())
    end)

    on_exit(fn ->
      System.delete_env("KLIPY_API_KEY")
      Application.delete_env(:dissonance, :gifs_http)
    end)

    billing(true)
    per_day(2)

    user = insert_user("Gifeira")
    {:ok, server} = Servers.create_server(user, %{name: "Casa"})
    %{user: user, server: server}
  end

  describe "whose limit it is" do
    test "someone whose servers are all free has the free plan's", %{user: user} do
      assert Plans.gif_searches_per_day(user.id) == 2

      {:ok, _} = Servers.create_server(user, %{name: "Outra"})
      assert Plans.gif_searches_per_day(user.id) == 2
    end

    test "someone in no server has it too" do
      assert Plans.gif_searches_per_day(insert_user("Sozinha").id) == 2
    end

    test "someone in a paid or a legacy server has none", %{user: user, server: server} do
      for plan <- ["paid", "legacy"] do
        friend = insert_user("Amiga")
        {:ok, other} = Servers.create_server(insert_user("Dono"), %{name: "Grande"})
        {:ok, other} = Plans.set_plan(other, plan, 10)
        {:ok, invite} = Servers.create_invite(other, Repo.get!(User, other.owner_id))
        {:ok, _} = Servers.consume_invite(invite.code, friend)

        # Also in a free one: the best of their servers counts.
        {:ok, invite} = Servers.create_invite(server, user)
        {:ok, _} = Servers.consume_invite(invite.code, friend)

        assert Plans.gif_searches_per_day(friend.id) == nil
      end
    end

    test "the limit comes back when they leave the paid server", %{user: user, server: server} do
      {:ok, paid} = Plans.set_plan(server, "paid", 5)
      assert Plans.gif_searches_per_day(user.id) == nil

      {:ok, _} = Plans.set_plan(paid, "free")
      assert Plans.gif_searches_per_day(user.id) == 2
    end

    test "a platform admin's hidden entry in a paid server gives them none", %{user: user} do
      {:ok, paid} = Servers.create_server(insert_user("Dono"), %{name: "Grande"})
      {:ok, paid} = Plans.set_plan(paid, "paid", 10)

      %Dissonance.Servers.ServerMember{hidden: true}
      |> Dissonance.Servers.ServerMember.changeset(%{
        server_id: paid.id,
        user_id: user.id,
        joined_at: DateTime.truncate(DateTime.utc_now(), :second)
      })
      |> Repo.insert!()

      assert Plans.gif_searches_per_day(user.id) == 2
    end

    test "nobody has one where hosting is not charged", %{user: user} do
      billing(false)
      assert Plans.gif_searches_per_day(user.id) == nil
      assert Dissonance.Gifs.daily_searches(user.id) == nil
    end
  end

  describe "searching" do
    test "is refused after the day's searches, and the status counts them", %{
      conn: conn,
      user: user
    } do
      if redis_up?() do
        assert status(conn, user) == %{"max" => 2, "used" => 0}

        assert conn |> search(user, "gatos") |> json_response(200)
        assert conn |> search(user, "cachorros") |> json_response(200)
        assert status(conn, user) == %{"max" => 2, "used" => 2}

        assert conn |> search(user, "capivaras") |> json_response(403) ==
                 %{"error" => "plan_limit", "limit" => "gifSearchesPerDay", "max" => 2}

        # The refused search never reached the provider.
        assert_received {:provider, "/api/v1/k-test/gifs/search"}
        assert_received {:provider, "/api/v1/k-test/gifs/search"}
        refute_received {:provider, _}
      end
    end

    test "an answer from the cache is free, also after the limit", %{conn: conn, user: user} do
      if redis_up?() do
        assert conn |> search(user, "gatos") |> json_response(200)
        assert conn |> search(user, "gatos") |> json_response(200)
        assert status(conn, user) == %{"max" => 2, "used" => 1}

        assert conn |> search(user, "cachorros") |> json_response(200)
        assert conn |> search(user, "capivaras") |> json_response(403)
        assert conn |> search(user, "gatos") |> json_response(200)
      end
    end

    test "another page of results is another search", %{conn: conn, user: user} do
      if redis_up?() do
        assert conn |> search(user, "gatos") |> json_response(200)

        assert conn
               |> as(user)
               |> get("/api/gifs/search", %{q: "gatos", next: "2"})
               |> json_response(200)

        assert status(conn, user) == %{"max" => 2, "used" => 2}
      end
    end

    test "the trending list is free, also after the limit", %{conn: conn, user: user} do
      if redis_up?() do
        assert conn |> as(user) |> get(~p"/api/gifs/trending") |> json_response(200)
        assert status(conn, user) == %{"max" => 2, "used" => 0}

        assert conn |> search(user, "gatos") |> json_response(200)
        assert conn |> search(user, "cachorros") |> json_response(200)

        Redix.command(:redix, ["DEL", "gifs:klipy:~trending:0"])
        assert conn |> as(user) |> get(~p"/api/gifs/trending") |> json_response(200)
      end
    end

    test "a search the provider failed does not count", %{conn: conn, user: user} do
      if redis_up?() do
        Req.Test.stub(Dissonance.Gifs, fn conn -> Plug.Conn.send_resp(conn, 500, "boom") end)

        assert conn |> search(user, "gatos") |> json_response(502)
        assert status(conn, user) == %{"max" => 2, "used" => 0}
      end
    end

    test "each person has their own count", %{conn: conn, user: user} do
      if redis_up?() do
        other = insert_user("Outra")

        assert conn |> search(user, "gatos") |> json_response(200)
        assert conn |> search(user, "cachorros") |> json_response(200)
        assert conn |> search(user, "capivaras") |> json_response(403)

        assert conn |> search(other, "capivaras") |> json_response(200)
        assert status(conn, other) == %{"max" => 2, "used" => 1}
      end
    end

    test "someone in a paid server searches without limit, and nothing is counted", %{
      conn: conn,
      user: user,
      server: server
    } do
      {:ok, _} = Plans.set_plan(server, "paid", 5)

      for query <- ["gatos", "cachorros", "capivaras", "lontras"] do
        assert conn |> search(user, query) |> json_response(200)
      end

      assert status(conn, user) == nil
    end

    test "nobody is limited where hosting is not charged", %{conn: conn, user: user} do
      billing(false)

      for query <- ["gatos", "cachorros", "capivaras"] do
        assert conn |> search(user, query) |> json_response(200)
      end

      assert status(conn, user) == nil
    end
  end
end
