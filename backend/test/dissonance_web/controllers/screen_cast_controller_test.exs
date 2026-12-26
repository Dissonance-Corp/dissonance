defmodule DissonanceWeb.ScreenCastControllerTest do
  # Changes the process environment (the Cast settings), so it cannot run alongside other tests.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.{Accounts, Channels, Servers}
  alias Dissonance.Accounts.User

  @vars ~w(CAST_APPLICATION_ID CAST_RECEIVER_URL FRONTEND_URL LIVEKIT_URL LIVEKIT_CAST_URL)
  @receiver "https://receiver.example.com"

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "sc_#{n}@example.com", google_sub: "sc_sub_#{n}", display_name: "SC #{n}"})
    |> Repo.insert!()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  setup %{conn: conn} do
    saved = Map.new(@vars, &{&1, System.get_env(&1)})
    on_exit(fn -> Enum.each(saved, fn {k, v} -> if v, do: System.put_env(k, v), else: System.delete_env(k) end) end)

    System.put_env("CAST_APPLICATION_ID", "ABC12345")
    System.put_env("CAST_RECEIVER_URL", @receiver <> "/receiver/")
    System.put_env("FRONTEND_URL", "https://app.example.com")
    System.put_env("LIVEKIT_URL", "wss://lk.example.com")
    System.delete_env("LIVEKIT_CAST_URL")

    owner = insert_user()
    member = insert_user()
    stranger = insert_user()
    {:ok, server} = Servers.create_server(owner, %{name: "Casa"})
    {:ok, voice} = Channels.create_channel(server, %{name: "Sala", type: "voice"})
    {:ok, _} = Servers.add_member(server, member)

    # The member is in the call, as LiveKit sees it.
    Dissonance.FakeLiveKit.put_rooms(%{voice.id => [member.id]})

    %{conn: conn, member: member, stranger: stranger, voice: voice}
  end

  defp launch_token(ctx, params \\ %{}) do
    conn = ctx.conn |> as(ctx.member) |> post(~p"/api/channels/#{ctx.voice.id}/screen-cast/launch", params)
    json_response(conn, 200)["data"]["launchToken"]
  end

  describe "GET /api/screen-cast/config" do
    test "tells the app whether Cast is on and which application to use", ctx do
      conn = ctx.conn |> as(ctx.member) |> get(~p"/api/screen-cast/config")
      assert json_response(conn, 200) == %{"data" => %{"enabled" => true, "applicationId" => "ABC12345"}}

      System.delete_env("CAST_APPLICATION_ID")
      conn = ctx.conn |> as(ctx.member) |> get(~p"/api/screen-cast/config")
      assert json_response(conn, 200) == %{"data" => %{"enabled" => false}}
    end

    test "needs a session", ctx do
      assert ctx.conn |> get(~p"/api/screen-cast/config") |> json_response(401)
    end
  end

  describe "POST /api/channels/:id/screen-cast/launch" do
    test "gives a member a launch token", ctx do
      conn = ctx.conn |> as(ctx.member) |> post(~p"/api/channels/#{ctx.voice.id}/screen-cast/launch")
      assert %{"data" => %{"launchToken" => token, "expiresIn" => 120}} = json_response(conn, 200)
      assert is_binary(token)
    end

    test "403 for someone outside the server", ctx do
      conn = ctx.conn |> as(ctx.stranger) |> post(~p"/api/channels/#{ctx.voice.id}/screen-cast/launch")
      assert json_response(conn, 403)
    end

    test "403 for a member who is not in the call", ctx do
      Dissonance.FakeLiveKit.put_rooms(%{ctx.voice.id => []})
      conn = ctx.conn |> as(ctx.member) |> post(~p"/api/channels/#{ctx.voice.id}/screen-cast/launch")
      assert json_response(conn, 403)
    end

    test "503 when Cast is not configured", ctx do
      System.delete_env("CAST_RECEIVER_URL")
      conn = ctx.conn |> as(ctx.member) |> post(~p"/api/channels/#{ctx.voice.id}/screen-cast/launch")
      assert json_response(conn, 503)
    end

    test "needs a session", ctx do
      assert ctx.conn |> post(~p"/api/channels/#{ctx.voice.id}/screen-cast/launch") |> json_response(401)
    end
  end

  describe "POST /api/screen-cast/receiver/authorize" do
    test "the Receiver trades the launch token without a session", ctx do
      token = launch_token(ctx)

      conn =
        build_conn()
        |> put_req_header("origin", @receiver)
        |> post(~p"/api/screen-cast/receiver/authorize", %{launch_token: token})

      body = json_response(conn, 200)
      assert body["room"] == ctx.voice.id
      assert body["url"] == "wss://lk.example.com"
      assert body["identity"] == to_string(ctx.member.id)
      assert is_binary(body["token"])
      assert get_resp_header(conn, "access-control-allow-origin") == [@receiver]
    end

    test "tells the Receiver whose screen to play", ctx do
      token = launch_token(ctx, %{sharer: "someone-live"})

      conn =
        build_conn()
        |> put_req_header("origin", @receiver)
        |> post(~p"/api/screen-cast/receiver/authorize", %{launch_token: token})

      assert json_response(conn, 200)["sharer"] == "someone-live"
    end

    test "no sharer when the app did not name one", ctx do
      conn =
        build_conn()
        |> put_req_header("origin", @receiver)
        |> post(~p"/api/screen-cast/receiver/authorize", %{launch_token: launch_token(ctx)})

      assert json_response(conn, 200)["sharer"] == nil
    end

    test "401 for an invalid launch token", _ctx do
      conn =
        build_conn()
        |> put_req_header("origin", @receiver)
        |> post(~p"/api/screen-cast/receiver/authorize", %{launch_token: "nope"})

      assert json_response(conn, 401) == %{"error" => "invalid_launch"}
    end

    test "422 without a launch token", _ctx do
      conn = build_conn() |> put_req_header("origin", @receiver) |> post(~p"/api/screen-cast/receiver/authorize", %{})
      assert json_response(conn, 422)
    end

    test "another site's origin is refused here, as everywhere", ctx do
      token = launch_token(ctx)

      conn =
        build_conn()
        |> put_req_header("origin", "https://evil.example.com")
        |> post(~p"/api/screen-cast/receiver/authorize", %{launch_token: token})

      assert json_response(conn, 403) == %{"error" => "cross_origin_request"}
    end

    test "the Receiver's origin is accepted on its own endpoint only", ctx do
      conn =
        ctx.conn
        |> as(ctx.member)
        |> put_req_header("origin", @receiver)
        |> post(~p"/api/channels/#{ctx.voice.id}/screen-cast/launch")

      assert json_response(conn, 403) == %{"error" => "cross_origin_request"}
    end
  end
end
