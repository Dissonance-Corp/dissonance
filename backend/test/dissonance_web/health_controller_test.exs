defmodule DissonanceWeb.HealthControllerTest do
  use DissonanceWeb.ConnCase, async: false

  describe "GET /health" do
    test "returns 200 with status ok", %{conn: conn} do
      conn = get(conn, "/health")
      body = json_response(conn, 200)
      assert body["status"] == "ok"
      assert body["app"] == "dissonance"
      # Sign-in methods the clients may offer (start page).
      assert %{"password" => true, "registration" => _, "google" => _, "bootstrap" => _} =
               body["auth"]
    end

    test "Google sign-in is offered only when configured and switched on", %{conn: conn} do
      old_id = System.get_env("GOOGLE_CLIENT_ID")

      on_exit(fn ->
        System.delete_env("GOOGLE_LOGIN_ENABLED")
        if old_id, do: System.put_env("GOOGLE_CLIENT_ID", old_id), else: System.delete_env("GOOGLE_CLIENT_ID")
      end)

      System.put_env("GOOGLE_CLIENT_ID", "id.apps.googleusercontent.com")
      System.delete_env("GOOGLE_LOGIN_ENABLED")
      assert json_response(get(conn, "/health"), 200)["auth"]["google"] == false

      System.put_env("GOOGLE_LOGIN_ENABLED", "true")
      assert json_response(get(build_conn(), "/health"), 200)["auth"]["google"] == true

      System.delete_env("GOOGLE_CLIENT_ID")
      assert json_response(get(build_conn(), "/health"), 200)["auth"]["google"] == false
    end

    test "says whether a server's invite creates accounts: only when switched on, never when closed" do
      on_exit(fn -> Enum.each(~w(REGISTRATION SERVER_INVITE_SIGNUP), &System.delete_env/1) end)
      invites? = fn -> json_response(get(build_conn(), "/health"), 200)["auth"]["serverInvites"] end

      refute invites?.()
      System.put_env("SERVER_INVITE_SIGNUP", "on")
      assert invites?.()
      System.put_env("REGISTRATION", "closed")
      refute invites?.()
    end

    test "is also served under /api for proxies that only forward /api", %{conn: conn} do
      body = json_response(get(conn, "/api/health"), 200)
      assert body["app"] == "dissonance"
      assert body["auth"]["password"] == true
    end

    test "a blank SERVER_NAME reads as unset", %{conn: conn} do
      System.put_env("SERVER_NAME", "   ")
      on_exit(fn -> System.delete_env("SERVER_NAME") end)
      assert json_response(get(conn, "/api/health"), 200)["name"] == nil
      System.put_env("SERVER_NAME", " Friends ")
      assert json_response(get(build_conn(), "/api/health"), 200)["name"] == "Friends"
    end
  end
end
