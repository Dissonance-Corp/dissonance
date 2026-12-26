defmodule DissonanceWeb.TokenExposureTest do
  @moduledoc """
  The web app never sees its session token: it lives only in the HttpOnly cookie.

  Before, `/api/me` (and the login answer) returned the raw token so the web app could
  open its websocket with it. Any script injected into the page could read it and use the
  account from anywhere, which is what the HttpOnly cookie is meant to prevent.
  """
  use DissonanceWeb.ConnCase, async: true

  import Phoenix.ChannelTest, only: [subscribe_and_join: 3]
  require Phoenix.ChannelTest

  alias Dissonance.Accounts
  alias DissonanceWeb.UserSocket

  @password "correct horse battery"

  defp user do
    n = System.unique_integer([:positive])

    Repo.insert!(%Dissonance.Accounts.User{
      username: "tk#{n}",
      email: "tk#{n}@example.com",
      display_name: "Ana",
      password_hash: Argon2.hash_pwd_salt(@password)
    })
  end

  defp login(conn, user) do
    post(conn, "/auth/password/login", %{username: user.username, password: @password})
  end

  test "/api/me has no token", %{conn: conn} do
    u = user()
    {:ok, {token, _}} = Accounts.create_session(u)
    data = conn |> init_test_session(%{token: token}) |> get(~p"/api/me") |> json_response(200) |> Map.get("data")

    assert data["id"] == u.id
    refute Map.has_key?(data, "token")
  end

  test "a browser's login gets only the cookie", %{conn: conn} do
    u = user()
    # A device the account already trusts: a new one is asked for an e-mailed code first
    # (see DeviceChallengeTest).
    device = Accounts.DeviceChallenge.trust!(u)

    conn =
      conn
      |> put_req_header("origin", "http://localhost:5173")
      |> put_req_cookie("_dissonance_device", device)
      |> login(u)

    assert %{"userId" => id} = body = json_response(conn, 200)
    assert id == u.id
    refute Map.has_key?(body, "token")

    # The cookie session works for the API.
    assert conn |> recycle() |> get(~p"/api/me") |> json_response(200)
  end

  test "the native apps (no Origin) still get the token", %{conn: conn} do
    u = user()
    # A device the account already trusts (a new one gets the e-mailed code first).
    device = Accounts.DeviceChallenge.trust!(u)

    assert %{"token" => token} =
             conn
             |> post("/auth/password/login", %{username: u.username, password: @password, device: device})
             |> json_response(200)
    assert {:ok, %{id: id}} = Accounts.get_user_by_session_token(token)
    assert id == u.id
  end

  test "the socket signs in from the session cookie, without a token param" do
    u = user()
    {:ok, {token, _}} = Accounts.create_session(u)

    {:ok, socket} = Phoenix.ChannelTest.connect(UserSocket, %{}, connect_info: %{session: %{"token" => token}})
    assert socket.assigns.current_user.id == u.id
    assert {:ok, _, _} = subscribe_and_join(socket, "user:#{u.id}", %{})
  end
end
