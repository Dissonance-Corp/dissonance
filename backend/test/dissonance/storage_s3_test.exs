defmodule Dissonance.StorageS3Test do
  @moduledoc """
  The S3 copy of an upload with the real ExAws client, against a local HTTP server that
  stands in for the bucket.
  """
  use ExUnit.Case, async: false

  import ExUnit.CaptureLog

  alias Dissonance.Storage

  defmodule Bucket do
    import Plug.Conn

    def init(opts), do: opts

    def call(conn, test: test, status: status) do
      {:ok, body, conn} = read_body(conn)
      send(test, {:s3, conn.method, conn.request_path, body, get_req_header(conn, "content-type")})
      # Like S3, a refusal repeats the access key.
      send_resp(conn, status, "<Error><AWSAccessKeyId>test-access-key</AWSAccessKeyId></Error>")
    end
  end

  setup do
    before = for {app, key} <- [dissonance: :s3_mirror, ex_aws: :s3, ex_aws: :access_key_id], do: {app, key, Application.fetch_env(app, key)}

    on_exit(fn ->
      for {app, key, value} <- before do
        case value do
          {:ok, value} -> Application.put_env(app, key, value)
          :error -> Application.delete_env(app, key)
        end
      end
    end)

    Application.put_env(:dissonance, :s3_mirror, true)
    Application.put_env(:ex_aws, :access_key_id, "test-access-key")

    path = Path.join(System.tmp_dir!(), "s3_#{System.unique_integer([:positive])}.txt")
    File.write!(path, "the file")
    on_exit(fn -> File.rm(path) end)
    %{path: path}
  end

  defp bucket(status) do
    server = start_supervised!({Bandit, plug: {Bucket, test: self(), status: status}, ip: {127, 0, 0, 1}, port: 0, startup_log: false})
    {:ok, {_, port}} = ThousandIsland.listener_info(server)
    point_at(port)
  end

  defp point_at(port),
    do: Application.put_env(:ex_aws, :s3, scheme: "http://", host: "127.0.0.1", port: port, region: "us-east-1")

  test "a copy is a PUT of the file, and deleting it a DELETE", %{path: path} do
    bucket(200)

    assert capture_log(fn ->
             assert :ok = Storage.mirror_to_s3("uploads/a.txt", path, "text/plain")
             assert :ok = Storage.delete_s3_copy("uploads/a.txt")
           end) == ""

    assert_received {:s3, "PUT", "/dissonance/uploads/a.txt", "the file", ["text/plain"]}
    assert_received {:s3, "DELETE", "/dissonance/uploads/a.txt", _, _}
  end

  test "a refusal is logged without the credentials, and is still :ok", %{path: path} do
    bucket(403)

    for call <- [fn -> Storage.mirror_to_s3("uploads/a.txt", path, "text/plain") end, fn -> Storage.delete_s3_copy("uploads/a.txt") end] do
      log = capture_log(fn -> assert :ok = call.() end)
      assert log =~ "[Storage]"
      assert log =~ "HTTP 403"
      refute log =~ "test-access-key"
    end
  end

  test "a bucket that can't be reached, or a file that can't be read, is logged and still :ok", %{path: path} do
    # A port that was free a moment ago: nothing listens on it.
    {:ok, socket} = :gen_tcp.listen(0, ip: {127, 0, 0, 1})
    {:ok, port} = :inet.port(socket)
    :gen_tcp.close(socket)
    point_at(port)

    assert capture_log(fn -> assert :ok = Storage.mirror_to_s3("uploads/a.txt", path, "text/plain") end) =~ "[Storage]"
    assert capture_log(fn -> assert :ok = Storage.mirror_to_s3("uploads/a.txt", path <> ".gone", "text/plain") end) =~ "[Storage]"
  end

  test "production copies to a real bucket, not to LocalStack on its own disk" do
    keys = %{"S3_ACCESS_KEY" => "k", "S3_SECRET_KEY" => "s"}

    assert {false, _} = runtime(:prod, %{})
    assert {false, _} = runtime(:prod, Map.put(keys, "S3_ENDPOINT", "http://localstack:4566"))
    assert {true, _} = runtime(:dev, Map.put(keys, "S3_ENDPOINT", "http://localstack:4566"))

    assert {true, s3} = runtime(:prod, Map.put(keys, "S3_ENDPOINT", "https://id.r2.cloudflarestorage.com"))
    assert {s3[:scheme], s3[:host], s3[:port]} == {"https://", "id.r2.cloudflarestorage.com", 443}

    # No endpoint: ExAws's own default, Amazon S3 in the region.
    assert {true, [region: "us-east-1"]} = runtime(:prod, keys)
    refute Application.get_env(:ex_aws, :s3)[:host]
  end

  # `{copies?, S3 settings}` that config/runtime.exs gives with these variables.
  defp runtime(env, vars) do
    names = ~w(S3_ENDPOINT S3_ACCESS_KEY S3_SECRET_KEY S3_REGION SECRET_KEY_BASE DATABASE_URL FRONTEND_URL PUBLIC_URL)
    before = Map.new(names, &{&1, System.get_env(&1)})
    base = %{"SECRET_KEY_BASE" => "x", "DATABASE_URL" => "ecto://a:b@localhost/c", "FRONTEND_URL" => "https://a.test"}
    System.put_env(Map.merge(Map.new(names, &{&1, nil}), Map.merge(base, vars)))

    try do
      config = Config.Reader.read!("config/runtime.exs", env: env)
      {config[:dissonance][:s3_mirror], config[:ex_aws][:s3]}
    after
      System.put_env(before)
    end
  end
end
