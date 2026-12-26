defmodule DissonanceWeb.OriginCheckTest do
  @moduledoc """
  Writes started by another site's page are refused (CSRF).

  Before, nothing compared `Origin`: the session cookie's `SameSite=Lax` was the only
  barrier, and a cross-site form could sign a victim in as the attacker (login CSRF).
  """
  # Not async: cases change FRONTEND_URL.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias DissonanceWeb.OriginCheck

  setup do
    previous = System.get_env("FRONTEND_URL")
    System.put_env("FRONTEND_URL", "https://www.dissonance.com.br")

    on_exit(fn ->
      if previous, do: System.put_env("FRONTEND_URL", previous), else: System.delete_env("FRONTEND_URL")
    end)

    n = System.unique_integer([:positive])

    user =
      %User{}
      |> User.changeset(%{email: "o_#{n}@example.com", google_sub: "o_sub_#{n}", display_name: "Ana"})
      |> Repo.insert!()

    {:ok, {token, _}} = Accounts.create_session(user)
    %{signed_in: fn conn -> init_test_session(conn, %{token: token}) end}
  end

  defp create_server(conn, origin) do
    conn = if origin, do: put_req_header(conn, "origin", origin), else: conn
    post(conn, ~p"/api/servers", %{name: "Casa"})
  end

  test "a write from another site is refused, even with the session cookie", %{conn: conn, signed_in: signed_in} do
    for origin <- ["https://evil.example", "https://evil.dissonance.com.br", "null", "http://www.dissonance.com.br"] do
      assert %{"error" => "cross_origin_request"} =
               conn |> signed_in.() |> create_server(origin) |> json_response(403)
    end
  end

  test "the app's own addresses pass (www and the bare domain)", %{conn: conn, signed_in: signed_in} do
    for origin <- ["https://www.dissonance.com.br", "https://dissonance.com.br", "https://WWW.Dissonance.com.br:443"] do
      assert conn |> signed_in.() |> create_server(origin) |> json_response(201)
    end
  end

  test "no Origin (desktop app, curl) passes", %{conn: conn, signed_in: signed_in} do
    assert conn |> signed_in.() |> create_server(nil) |> json_response(201)
  end

  test "reads are not refused, but another site's page is never signed in by the cookie", %{conn: conn, signed_in: signed_in} do
    # Not a 403 from OriginCheck: the request goes on, without the session the cookie holds
    # (AuthPlug, docs/federation.md 7.4).
    assert conn |> signed_in.() |> put_req_header("origin", "https://evil.example") |> get(~p"/api/servers") |> json_response(401)
    assert conn |> signed_in.() |> get(~p"/api/servers") |> json_response(200)
  end

  test "a cross-site form can't sign anyone in (login CSRF)", %{conn: conn} do
    conn =
      conn
      |> put_req_header("origin", "https://evil.example")
      |> put_req_header("content-type", "application/x-www-form-urlencoded")
      |> post("/auth/password/login", "username=attacker&password=whatever")

    assert json_response(conn, 403)
  end

  test "in development localhost and 127.0.0.1 are the same server" do
    System.put_env("FRONTEND_URL", "http://localhost:5173")
    assert OriginCheck.allowed?("http://127.0.0.1:5173")
    assert OriginCheck.allowed?("http://localhost:5173")
    refute OriginCheck.allowed?("http://localhost:3000")
  end
end
