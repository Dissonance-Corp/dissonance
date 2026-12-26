defmodule DissonanceWeb.GameArtControllerTest do
  # The Steam stub is set in the application environment, shared by every test.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.GameArt

  # The smallest thing that looks like a PNG: its signature.
  @png <<0x89, "PNG", 0x0D, 0x0A, 0x1A, 0x0A>> <> String.duplicate("x", 64)

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "game_#{n}@example.com", google_sub: "game_sub_#{n}", display_name: "Game #{n}"})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    conn |> init_test_session(%{token: token})
  end

  # CI has no Redis: then icons can't be kept, and sending one answers 503 instead.
  defp redis_up?, do: match?({:ok, "PONG"}, Redix.command(:redix, ["PING"]))

  # An app id with nothing cached. Redis outlives the test run and `unique_integer` restarts at
  # each run, so an id could come back with a "none" an earlier run stored (the redirect test
  # then got 404 now and then): the cache entry is dropped too.
  defp fresh_app_id do
    id = 90_000_000 + :rand.uniform(9_000_000)
    if redis_up?(), do: Redix.command(:redix, ["DEL", "steam_header:#{id}"])
    id
  end

  setup %{conn: conn} do
    Application.put_env(:dissonance, :steam_http, plug: {Req.Test, Dissonance.GameArt})
    on_exit(fn -> Application.delete_env(:dissonance, :steam_http) end)
    %{conn: conn, player: insert_user(), friend: insert_user()}
  end

  describe "icon" do
    test "the player sends the game's icon and others see it, for that game only", ctx do
      :ok = Dissonance.DataCase.befriend(ctx.player, ctx.friend)
      conn = ctx.conn |> as(ctx.player) |> put(~p"/api/me/game-icon", %{game: "AION 2", image: Base.encode64(@png)})

      if redis_up?() do
        assert response(conn, 204)

        conn = ctx.conn |> as(ctx.friend) |> get(~p"/api/users/#{ctx.player.id}/game-icon", %{game: "AION 2"})
        assert response(conn, 200) == @png
        assert get_resp_header(conn, "content-type") |> hd() =~ "image/png"

        # The same game, written differently, is the same icon.
        conn = ctx.conn |> as(ctx.friend) |> get(~p"/api/users/#{ctx.player.id}/game-icon", %{game: "aion 2"})
        assert response(conn, 200) == @png

        conn = ctx.conn |> as(ctx.friend) |> get(~p"/api/users/#{ctx.player.id}/game-icon", %{game: "Dota 2"})
        assert json_response(conn, 404)

        # Only the player's own icon: the friend has none for the game.
        conn = ctx.conn |> as(ctx.player) |> get(~p"/api/users/#{ctx.friend.id}/game-icon", %{game: "AION 2"})
        assert json_response(conn, 404)
      else
        assert json_response(conn, 503)
      end
    end

    test "only who may see the player's presence gets it: a stranger can't ask what they play", ctx do
      stranger = insert_user()
      conn = ctx.conn |> as(ctx.player) |> put(~p"/api/me/game-icon", %{game: "AION 2", image: Base.encode64(@png)})

      if redis_up?() do
        assert response(conn, 204)
        conn = build_conn() |> as(stranger) |> get(~p"/api/users/#{ctx.player.id}/game-icon", %{game: "AION 2"})
        assert json_response(conn, 404)

        # Sharing a server is enough, as for presence.
        {:ok, server} = Dissonance.Servers.create_server(ctx.player, %{name: "Jogos"})
        {:ok, _} = Dissonance.Servers.add_member(server, stranger)
        conn = build_conn() |> as(stranger) |> get(~p"/api/users/#{ctx.player.id}/game-icon", %{game: "AION 2"})
        assert response(conn, 200) == @png
      else
        assert json_response(conn, 503)
      end
    end

    test "the profile's games say which have an icon, so it shows there too", ctx do
      for {name, seconds} <- [{"AION 2", 600}, {"Dota 2", 60}] do
        Repo.insert!(%Dissonance.Profiles.UserGame{
          user_id: ctx.player.id,
          name: name,
          total_seconds: seconds,
          last_seen_at: DateTime.utc_now(:second)
        })
      end

      icon = %{game: "AION 2", image: Base.encode64(@png)}
      ctx.conn |> as(ctx.player) |> put(~p"/api/me/game-icon", icon)

      games =
        ctx.conn
        |> as(ctx.player)
        |> get(~p"/api/users/#{ctx.player.id}/profile")
        |> json_response(200)
        |> get_in(["data", "games"])

      # Without Redis there are no icons, and every game says so.
      assert Enum.map(games, &{&1["name"], &1["icon"]}) == [{"AION 2", redis_up?()}, {"Dota 2", false}]
    end

    test "accepts a data URL", ctx do
      image = "data:image/png;base64," <> Base.encode64(@png)
      conn = ctx.conn |> as(ctx.player) |> put(~p"/api/me/game-icon", %{game: "Valheim", image: image})
      if redis_up?(), do: assert(response(conn, 204)), else: assert(json_response(conn, 503))
    end

    test "refuses what is not an image, a too big one, or no game", ctx do
      conn = ctx.conn |> as(ctx.player)

      assert json_response(put(conn, ~p"/api/me/game-icon", %{game: "Valheim", image: Base.encode64("hello")}), 422)

      big = <<0x89, "PNG", 0x0D, 0x0A, 0x1A, 0x0A>> <> String.duplicate("x", GameArt.max_icon_bytes())
      assert json_response(put(conn, ~p"/api/me/game-icon", %{game: "Valheim", image: Base.encode64(big)}), 422)

      assert json_response(put(conn, ~p"/api/me/game-icon", %{game: "  ", image: Base.encode64(@png)}), 422)
      assert json_response(put(conn, ~p"/api/me/game-icon", %{image: Base.encode64(@png)}), 422)
    end

    test "needs to be signed in", ctx do
      conn = get(ctx.conn, ~p"/api/users/#{ctx.player.id}/game-icon", %{game: "AION 2"})
      assert conn.status == 401
    end
  end

  describe "steam cover" do
    test "redirects to the cover the Steam store names", ctx do
      id = fresh_app_id()
      url = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/#{id}/abc123/header.jpg?t=1"

      Req.Test.stub(Dissonance.GameArt, fn conn ->
        assert Plug.Conn.fetch_query_params(conn).query_params["appids"] == to_string(id)
        Req.Test.json(conn, %{to_string(id) => %{"success" => true, "data" => %{"header_image" => url}}})
      end)

      conn = ctx.conn |> as(ctx.player) |> get(~p"/api/steam/apps/#{id}/header")
      assert redirected_to(conn, 302) == url
    end

    test "a game Steam does not know, or a cover outside Steam, is not found", ctx do
      id = fresh_app_id()
      Req.Test.stub(Dissonance.GameArt, fn conn -> Req.Test.json(conn, %{to_string(id) => %{"success" => false}}) end)
      assert json_response(ctx.conn |> as(ctx.player) |> get(~p"/api/steam/apps/#{id}/header"), 404)

      other = fresh_app_id()

      Req.Test.stub(Dissonance.GameArt, fn conn ->
        Req.Test.json(conn, %{
          to_string(other) => %{"success" => true, "data" => %{"header_image" => "https://evil.example.com/x.jpg"}}
        })
      end)

      assert json_response(ctx.conn |> as(ctx.player) |> get(~p"/api/steam/apps/#{other}/header"), 404)
    end

    test "an invalid id is not found, without asking Steam", ctx do
      Req.Test.stub(Dissonance.GameArt, fn _conn -> flunk("Steam must not be asked") end)
      assert json_response(ctx.conn |> as(ctx.player) |> get(~p"/api/steam/apps/abc/header"), 404)
      assert json_response(ctx.conn |> as(ctx.player) |> get(~p"/api/steam/apps/0/header"), 404)
    end

    test "Steam down answers 503", ctx do
      id = fresh_app_id()
      Req.Test.stub(Dissonance.GameArt, fn conn -> Plug.Conn.send_resp(conn, 500, "down") end)
      assert json_response(ctx.conn |> as(ctx.player) |> get(~p"/api/steam/apps/#{id}/header"), 503)
    end
  end

  describe "decorate" do
    test "adds a valid Steam id and the icon only when the server has it" do
      user = insert_user()
      game = %{game: "AION 2"}

      assert GameArt.decorate(nil, user.id, %{"steam_app_id" => 3_393_110}) == nil
      assert GameArt.decorate(game, user.id, %{"steam_app_id" => 3_393_110}) == %{game: "AION 2", steam_app_id: 3_393_110}
      assert GameArt.decorate(game, user.id, %{"steam_app_id" => "3393110"}).steam_app_id == 3_393_110
      assert GameArt.decorate(game, user.id, %{"steam_app_id" => -1}) == game
      assert GameArt.decorate(game, user.id, %{"steam_app_id" => "x"}) == game

      # Says it has an icon but never sent one.
      assert GameArt.decorate(game, user.id, %{"has_icon" => true}) == game

      if redis_up?() do
        :ok = GameArt.put_icon(user, "AION 2", @png)
        assert GameArt.decorate(game, user.id, %{"has_icon" => true}) == %{game: "AION 2", icon: true}
        # Without the flag the icon is not announced (the app did not send it this time).
        assert GameArt.decorate(game, user.id, %{}) == game
      end
    end
  end
end
