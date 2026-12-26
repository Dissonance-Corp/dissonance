defmodule DissonanceWeb.NativeAuthTest do
  use DissonanceWeb.ConnCase, async: true

  alias Dissonance.Accounts.NativeAuth

  @verifier "dissonance-test-verifier-0123456789-abcdefghijklmnop"

  defp challenge, do: NativeAuth.challenge(@verifier)

  # A Google account allowed to sign up (REGISTRATION=invite: the admins' allowlist).
  defp google_auth(email) do
    Dissonance.Accounts.allow_email(email)

    %Ueberauth.Auth{
      uid: "sub_#{System.unique_integer([:positive])}",
      info: %Ueberauth.Auth.Info{email: email, name: "Native Tester", image: nil}
    }
  end

  # Runs the OAuth callback as if Google had just returned `email`, for a
  # sign-in that started in loopback mode.
  defp loopback_callback(conn, email, port \\ 53_123) do
    conn
    |> init_test_session(%{
      auth_native: %{"port" => port, "state" => "state-abcdefgh", "challenge" => challenge()}
    })
    |> Plug.Conn.assign(:ueberauth_auth, google_auth(email))
    |> DissonanceWeb.AuthController.callback(%{})
  end

  defp code_from(conn) do
    location = redirected_to(conn, 302)
    uri = URI.parse(location)
    assert uri.scheme == "http"
    assert uri.host == "127.0.0.1"
    assert uri.path == "/callback"
    q = URI.decode_query(uri.query)
    assert q["state"] == "state-abcdefgh"
    refute Map.has_key?(q, "token"), "no session token in the redirect URL"
    q["code"]
  end

  describe "NativeAuth codes" do
    test "redeem once with the right verifier" do
      code = NativeAuth.mint(Ecto.UUID.generate(), challenge())
      assert {:ok, _} = NativeAuth.redeem(code, @verifier)
      assert {:error, :invalid_code} = NativeAuth.redeem(code, @verifier)
    end

    test "a wrong verifier fails and burns the code" do
      code = NativeAuth.mint(Ecto.UUID.generate(), challenge())
      assert {:error, :bad_verifier} = NativeAuth.redeem(code, "nope")
      assert {:error, :invalid_code} = NativeAuth.redeem(code, @verifier)
    end

    test "validators" do
      assert NativeAuth.valid_port?("53123")
      refute NativeAuth.valid_port?("80")
      refute NativeAuth.valid_port?("70000")
      refute NativeAuth.valid_port?("12ab")
      assert NativeAuth.valid_state?("abcdefgh_-12")
      refute NativeAuth.valid_state?("short")
      refute NativeAuth.valid_state?("has space here")
      assert NativeAuth.valid_challenge?(challenge())
      refute NativeAuth.valid_challenge?("abc")
    end
  end

  describe "GET /auth/desktop/google (loopback mode)" do
    test "valid params start the Google flow", %{conn: conn} do
      conn =
        get(conn, "/auth/desktop/google", %{
          "port" => "53123",
          "state" => "state-abcdefgh",
          "code_challenge" => challenge()
        })

      assert redirected_to(conn, 302) == "/auth/google"
      assert %{"port" => 53_123} = get_session(conn, :auth_native)
    end

    test "rejects bad params", %{conn: conn} do
      conn =
        get(conn, "/auth/desktop/google", %{
          "port" => "22",
          "state" => "state-abcdefgh",
          "code_challenge" => challenge()
        })

      assert json_response(conn, 400)["error"] =~ "invalid"
    end

    # The old deep-link mode handed a raw session token to `dissonance://auth?token=…`.
    test "no parameters (the old deep-link mode) is refused and starts nothing", %{conn: conn} do
      conn = get(conn, "/auth/desktop/google")

      assert json_response(conn, 400)["error"] =~ "invalid"
      assert get_session(conn, :auth_native) == nil
    end
  end

  describe "web sign-in (no native intent)" do
    test "a session that still says `auth_native: true` (old flow) gets a cookie, never a token in a link",
         %{conn: conn} do
      email = "web_#{System.unique_integer([:positive])}@example.com"

      conn =
        conn
        |> init_test_session(%{auth_native: true})
        |> put_req_header("x-forwarded-host", "evil.example")
        |> Plug.Conn.assign(:ueberauth_auth, google_auth(email))
        |> DissonanceWeb.AuthController.callback(%{})

      location = redirected_to(conn, 302)
      refute location =~ "dissonance://"
      refute location =~ "token="
      # The forwarded host is ignored: the redirect goes to the configured app.
      refute location =~ "evil.example"
      assert location =~ ~r{/app$}
      assert is_binary(get_session(conn, :token))
    end
  end

  describe "mobile mode (Capacitor app)" do
    defp mobile_callback(conn, email) do
      conn
      |> init_test_session(%{
        auth_native: %{"mobile" => true, "state" => "state-abcdefgh", "challenge" => challenge()}
      })
      |> Plug.Conn.assign(:ueberauth_auth, google_auth(email))
      |> DissonanceWeb.AuthController.callback(%{})
    end

    test "valid params start the Google flow", %{conn: conn} do
      conn =
        get(conn, "/auth/desktop/google", %{
          "mobile" => "1",
          "state" => "state-abcdefgh",
          "code_challenge" => challenge()
        })

      assert redirected_to(conn, 302) == "/auth/google"
      assert %{"mobile" => true} = get_session(conn, :auth_native)
    end

    test "rejects a bad state", %{conn: conn} do
      conn =
        get(conn, "/auth/desktop/google", %{
          "mobile" => "1",
          "state" => "x",
          "code_challenge" => challenge()
        })

      assert json_response(conn, 400)["error"] =~ "invalid"
    end

    test "the callback returns to the dissonance:// link and the code opens a session",
         %{conn: conn} do
      email = "mobile_#{System.unique_integer([:positive])}@example.com"
      location = conn |> mobile_callback(email) |> redirected_to(302)

      uri = URI.parse(location)
      assert uri.scheme == "dissonance"
      assert uri.host == "auth"
      q = URI.decode_query(uri.query)
      assert q["state"] == "state-abcdefgh"
      refute Map.has_key?(q, "token"), "no session token in the redirect URL"

      signed_in = post_session(Jason.encode!(%{code: q["code"], code_verifier: @verifier}))
      assert response(signed_in, 204) == ""

      me = signed_in |> recycle() |> get("/api/me")
      assert json_response(me, 200)["data"]["email"] == email
    end
  end

  describe "callback → exchange" do
    test "full loopback sign-in yields a working session token", %{conn: conn} do
      email = "native_#{System.unique_integer([:positive])}@example.com"
      code = conn |> loopback_callback(email) |> code_from()

      conn2 =
        post(build_conn(), "/auth/desktop/exchange", %{code: code, code_verifier: @verifier})

      body = json_response(conn2, 200)
      assert is_binary(body["token"])

      me =
        build_conn()
        |> put_req_header("authorization", "Bearer " <> body["token"])
        |> get("/api/me")

      assert json_response(me, 200)["data"]["email"] == email
    end

    test "exchange rejects a wrong verifier and a replayed code", %{conn: conn} do
      email = "native_#{System.unique_integer([:positive])}@example.com"
      code = conn |> loopback_callback(email) |> code_from()

      bad = post(build_conn(), "/auth/desktop/exchange", %{code: code, code_verifier: "wrong"})
      assert json_response(bad, 401)

      replay =
        post(build_conn(), "/auth/desktop/exchange", %{code: code, code_verifier: @verifier})

      assert json_response(replay, 401)
    end

    test "exchange requires both fields" do
      assert json_response(post(build_conn(), "/auth/desktop/exchange", %{}), 400)
    end
  end

  describe "POST /auth/desktop/session (Electron: code → session cookie)" do
    defp post_session(params, content_type \\ "application/json") do
      build_conn()
      |> put_req_header("content-type", content_type)
      |> post("/auth/desktop/session", params)
    end

    test "sets a cookie session that works like a browser login", %{conn: conn} do
      email = "electron_#{System.unique_integer([:positive])}@example.com"
      code = conn |> loopback_callback(email) |> code_from()

      signed_in =
        post_session(Jason.encode!(%{code: code, code_verifier: @verifier}))

      assert response(signed_in, 204) == ""
      assert signed_in.resp_cookies != %{}, "the session cookie is set"

      # No token in the body or headers: it only lives in the signed cookie.
      assert get_resp_header(signed_in, "authorization") == []

      me = signed_in |> recycle() |> get("/api/me")
      assert json_response(me, 200)["data"]["email"] == email
    end

    test "a code works once", %{conn: conn} do
      code =
        conn
        |> loopback_callback("once_#{System.unique_integer([:positive])}@example.com")
        |> code_from()

      body = Jason.encode!(%{code: code, code_verifier: @verifier})

      assert response(post_session(body), 204)
      replay = post_session(body)
      assert json_response(replay, 401)
      assert replay.resp_cookies == %{}
    end

    test "a wrong verifier is refused, sets no cookie and burns the code", %{conn: conn} do
      code =
        conn
        |> loopback_callback("bad_#{System.unique_integer([:positive])}@example.com")
        |> code_from()

      bad = post_session(Jason.encode!(%{code: code, code_verifier: "wrong"}))
      assert json_response(bad, 401)
      assert bad.resp_cookies == %{}

      retry = post_session(Jason.encode!(%{code: code, code_verifier: @verifier}))
      assert json_response(retry, 401)
    end

    test "an expired code is refused" do
      code = Base.url_encode64(:crypto.strong_rand_bytes(32), padding: false)
      past = System.monotonic_time(:millisecond) - 1

      :ok = GenServer.call(NativeAuth, {:put, code, {Ecto.UUID.generate(), challenge(), past}})

      expired = post_session(Jason.encode!(%{code: code, code_verifier: @verifier}))
      assert json_response(expired, 401)
      assert expired.resp_cookies == %{}
    end

    test "an unknown code is refused" do
      unknown = post_session(Jason.encode!(%{code: "nope", code_verifier: @verifier}))
      assert json_response(unknown, 401)
    end

    test "form-encoded requests are refused, so another site's <form> cannot sign a victim in",
         %{conn: conn} do
      code =
        conn
        |> loopback_callback("csrf_#{System.unique_integer([:positive])}@example.com")
        |> code_from()

      form =
        post_session(
          URI.encode_query(%{code: code, code_verifier: @verifier}),
          "application/x-www-form-urlencoded"
        )

      assert json_response(form, 415)
      assert form.resp_cookies == %{}

      # The refused request did not consume the code.
      assert response(post_session(Jason.encode!(%{code: code, code_verifier: @verifier})), 204)
    end

    test "both fields are required" do
      assert json_response(post_session(Jason.encode!(%{})), 400)
      assert json_response(post_session(Jason.encode!(%{code: "x"})), 400)
    end
  end
end
