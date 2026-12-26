defmodule DissonanceWeb.RequestLimitsTest do
  @moduledoc """
  Request size limits and the client address behind the proxy.

  Before:
    * any route read bodies up to 300 MB (multipart written to disk) before the router,
      without being signed in; JSON too;
    * in production everyone reached the backend from the same address (the web
      container), so the per-IP login limits were shared by every user.
  """
  # Not async: cases change TRUST_PROXY.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.UploadLimits
  alias DissonanceWeb.{ClientIP, RequestSizePlug}

  setup do
    on_exit(fn -> System.delete_env("TRUST_PROXY") end)
    :ok
  end

  describe "body size" do
    test "a body announced over the limit is refused on any route, signed in or not", %{conn: conn} do
      conn =
        conn
        |> put_req_header("content-type", "multipart/form-data; boundary=x")
        |> put_req_header("content-length", "#{UploadLimits.request_max_bytes() + 1}")
        |> post("/api/health", "")

      assert %{"error" => "request_too_large"} = json_response(conn, 413)
    end

    test "the releases route keeps its larger limit" do
      big = UploadLimits.request_max_bytes() + 1
      assert big < RequestSizePlug.release_max_bytes()

      conn =
        Phoenix.ConnTest.build_conn(:post, "/api/desktop/releases", "")
        |> put_req_header("content-length", "#{big}")
        |> RequestSizePlug.call([])

      refute conn.halted

      over =
        Phoenix.ConnTest.build_conn(:post, "/api/desktop/releases", "")
        |> put_req_header("content-length", "#{RequestSizePlug.release_max_bytes() + 1}")
        |> RequestSizePlug.call([])

      assert over.halted and over.status == 413
    end

    test "a chunked body (no length) is refused outside the releases route" do
      conn =
        Phoenix.ConnTest.build_conn(:post, "/api/upload", "")
        |> put_req_header("transfer-encoding", "chunked")
        |> RequestSizePlug.call([])

      assert conn.halted and conn.status == 411

      release =
        Phoenix.ConnTest.build_conn(:post, "/api/desktop/releases", "")
        |> put_req_header("transfer-encoding", "chunked")
        |> RequestSizePlug.call([])

      refute release.halted
    end

    test "a JSON body over 1 MB is refused", %{conn: conn} do
      body = Jason.encode!(%{content: String.duplicate("a", 1_100_000)})

      assert_error_sent 413, fn ->
        conn |> put_req_header("content-type", "application/json") |> post("/api/health", body)
      end
    end

    test "text sent with a file is limited to 1 MB, the file itself is not", %{conn: conn} do
      part = fn disposition ->
        "--x\r\ncontent-disposition: form-data; name=\"f\"#{disposition}\r\n\r\n" <>
          String.duplicate("a", 1_100_000) <> "\r\n--x--\r\n"
      end

      conn = put_req_header(conn, "content-type", "multipart/form-data; boundary=x")

      assert_error_sent 413, fn -> post(conn, "/api/health", part.("")) end
      # Read in full: it gets as far as the router, which has no such route.
      assert post(conn, "/api/health", part.("; filename=\"a.txt\"")).status == 404
    end
  end

  describe "client address" do
    defp conn_from(xff) do
      conn = Phoenix.ConnTest.build_conn() |> Map.put(:remote_ip, {172, 18, 0, 3})
      if xff, do: put_req_header(conn, "x-forwarded-for", xff), else: conn
    end

    test "without TRUST_PROXY the header is ignored (anyone could pick their address)" do
      assert ClientIP.get(conn_from("6.6.6.6")) == "172.18.0.3"
    end

    test "with TRUST_PROXY the last entry is used: the one our proxy wrote" do
      System.put_env("TRUST_PROXY", "true")
      assert ClientIP.get(conn_from("200.1.2.3")) == "200.1.2.3"
      assert ClientIP.get(conn_from("6.6.6.6, 200.1.2.3")) == "200.1.2.3"
      assert ClientIP.get(conn_from(nil)) == "172.18.0.3"
    end

    test "with TRUST_PROXY, a request straight from the internet can't choose its address" do
      System.put_env("TRUST_PROXY", "true")

      direct =
        Phoenix.ConnTest.build_conn()
        |> Map.put(:remote_ip, {203, 0, 113, 9})
        |> put_req_header("x-forwarded-for", "6.6.6.6")

      assert ClientIP.get(direct) == "203.0.113.9"
    end

    test "the proxy can be on loopback or any private network, IPv4 or IPv6" do
      for ip <- [{127, 0, 0, 1}, {10, 0, 0, 2}, {172, 31, 255, 1}, {192, 168, 1, 1}, {0, 0, 0, 0, 0, 0, 0, 1},
                 {0xFD00, 0, 0, 0, 0, 0, 0, 1}, {0, 0, 0, 0, 0, 0xFFFF, 0xAC12, 0x0003}],
          do: assert(ClientIP.private?(ip), inspect(ip))

      for ip <- [{172, 32, 0, 1}, {203, 0, 113, 9}, {8, 8, 8, 8}, {0x2001, 0xDB8, 0, 0, 0, 0, 0, 1},
                 {0, 0, 0, 0, 0, 0xFFFF, 0x0808, 0x0808}],
          do: refute(ClientIP.private?(ip), inspect(ip))
    end

    test "different visitors get separate login limits behind the proxy", %{conn: conn} do
      System.put_env("TRUST_PROXY", "true")
      limit = DissonanceWeb.AuthRateLimit.client_ip(conn_from("200.1.2.3"))
      assert limit != DissonanceWeb.AuthRateLimit.client_ip(conn_from("200.9.9.9"))
      _ = conn
    end
  end
end
