defmodule DissonanceWeb.DesktopReleaseControllerTest do
  # Not async: the release token lives in the environment.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

  @token "test-release-token"

  setup do
    previous = System.get_env("DESKTOP_RELEASE_TOKEN")
    System.put_env("DESKTOP_RELEASE_TOKEN", @token)

    on_exit(fn ->
      if previous, do: System.put_env("DESKTOP_RELEASE_TOKEN", previous), else: System.delete_env("DESKTOP_RELEASE_TOKEN")
    end)

    :ok
  end

  defp insert_user(role) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "rel_#{n}@example.com", google_sub: "rel_sub_#{n}", display_name: "R #{n}", role: role})
    |> Repo.insert!()
    |> Dissonance.TeamFixtures.team_ready()
  end

  defp as(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp file(name, bytes) do
    path = Path.join(System.tmp_dir!(), "#{System.unique_integer([:positive])}-#{name}")
    File.write!(path, bytes)
    %Plug.Upload{path: path, filename: name, content_type: "application/octet-stream"}
  end

  defp publish(conn, attrs, headers \\ [{"x-release-token", @token}]) do
    conn = Enum.reduce(headers, conn, fn {k, v}, c -> put_req_header(c, k, v) end)

    post(
      conn,
      ~p"/api/desktop/releases",
      Map.merge(
        %{
          "client" => "native",
          "version" => "0.3.0",
          "platform" => "windows-x86_64",
          "kind" => "installer",
          "file" => file("dissonance-0.3.0-windows-x86_64-setup.exe", "exe bytes")
        },
        attrs
      )
    )
  end

  test "keeps the release job's signature with the build and hands it to the app", %{conn: conn} do
    signature = Base.encode64(:crypto.strong_rand_bytes(64))
    latest = fn -> conn |> get(~p"/api/desktop/releases/native/latest?platform=windows-x86_64") |> json_response(200) end

    assert %{"signature" => ^signature} = conn |> publish(%{"signature" => signature}) |> json_response(201)
    assert %{"version" => "0.3.0", "signature" => ^signature} = latest.()

    # Not a signature (too short, not base64): the build is not published.
    for bad <- ["abc", Base.encode64(:crypto.strong_rand_bytes(32)), String.duplicate("!", 88)] do
      assert %{"error" => "invalid release", "errors" => %{"signature" => _}} =
               conn |> publish(%{"version" => "0.3.1", "signature" => bad}) |> json_response(422)
    end

    assert %{"version" => "0.3.0"} = latest.()

    # The file published again: the signature is the new one's; without one, it has none.
    other = Base.encode64(:crypto.strong_rand_bytes(64))
    conn |> publish(%{"signature" => other}) |> json_response(201)
    assert %{"signature" => ^other} = latest.()
    conn |> publish(%{}) |> json_response(201)
    assert %{"signature" => nil} = latest.()
  end

  test "publishes with the release token and serves the latest per platform", %{conn: conn} do
    assert %{"version" => "0.3.0", "url" => "/uploads/desktop/native/0.3.0/dissonance-0.3.0-windows-x86_64-setup.exe", "sha256" => sha, "size" => 9} =
             conn |> publish(%{}) |> json_response(201)

    assert sha == :crypto.hash(:sha256, "exe bytes") |> Base.encode16(case: :lower)
    assert File.exists?(Path.expand("priv/static/uploads/desktop/native/0.3.0/dissonance-0.3.0-windows-x86_64-setup.exe"))

    # A testing build is newer but only the testing channel sees it.
    conn |> publish(%{"version" => "0.3.1-beta.1", "file" => file("dissonance-0.3.1-beta.1-windows-x86_64-setup.exe", "beta")}) |> json_response(201)
    # An older one never wins.
    conn |> publish(%{"version" => "0.2.4", "file" => file("dissonance-0.2.4-windows-x86_64-setup.exe", "old")}) |> json_response(201)

    assert %{"version" => "0.3.0"} = conn |> get(~p"/api/desktop/releases/native/latest?platform=windows-x86_64") |> json_response(200)

    assert %{"version" => "0.3.1-beta.1"} =
             conn |> get(~p"/api/desktop/releases/native/latest?platform=windows-x86_64&channel=testing") |> json_response(200)

    assert %{"error" => "no release"} = conn |> get(~p"/api/desktop/releases/native/latest?platform=macos-aarch64") |> json_response(404)
    assert %{"data" => [%{"version" => "0.3.1-beta.1"}, %{"version" => "0.3.0"}, %{"version" => "0.2.4"}]} =
             conn |> get(~p"/api/desktop/releases/native") |> json_response(200)
  end

  test "republishing the same file replaces it", %{conn: conn} do
    conn |> publish(%{}) |> json_response(201)
    assert %{"size" => 5, "sha256" => sha} = conn |> publish(%{"file" => file("dissonance-0.3.0-windows-x86_64-setup.exe", "fixed")}) |> json_response(201)
    assert %{"sha256" => ^sha} = conn |> get(~p"/api/desktop/releases/native/latest?platform=windows-x86_64") |> json_response(200)
  end

  test "needs the token or an admin", %{conn: conn} do
    assert %{"error" => "forbidden"} = conn |> publish(%{}, []) |> json_response(403)
    assert %{"error" => "forbidden"} = conn |> publish(%{}, [{"x-release-token", "wrong"}]) |> json_response(403)
    assert %{"error" => "forbidden"} = conn |> as(insert_user("member")) |> publish(%{}, []) |> json_response(403)
    assert %{"version" => "0.3.0"} = conn |> as(insert_user("admin")) |> publish(%{}, []) |> json_response(201)
  end

  describe "electron-updater feed" do
    defp publish_electron(conn, version, manifest) do
      installer = "Dissonance-#{version}-win-x64.exe"

      conn
      |> publish(%{"client" => "electron", "version" => version, "file" => file(installer, "installer #{version}")})
      |> json_response(201)

      conn
      |> publish(%{"client" => "electron", "version" => version, "kind" => "manifest", "file" => file("latest.yml", manifest)})
      |> json_response(201)
    end

    test "serves the newest latest.yml and installer as published", %{conn: conn} do
      publish_electron(conn, "0.2.9", "version: 0.2.9\npath: Dissonance-0.2.9-win-x64.exe\n")
      publish_electron(conn, "0.2.10", "version: 0.2.10\npath: Dissonance-0.2.10-win-x64.exe\n")
      publish_electron(conn, "0.3.0-beta.1", "version: 0.3.0-beta.1\n")

      res = get(conn, ~p"/api/desktop/feed/electron/latest.yml")
      assert response(res, 200) == "version: 0.2.10\npath: Dissonance-0.2.10-win-x64.exe\n"
      assert [content_type | _] = get_resp_header(res, "content-type")
      assert content_type =~ "yaml"

      assert response(get(conn, ~p"/api/desktop/feed/electron/latest.yml?channel=testing"), 200) =~ "0.3.0-beta.1"

      assert response(get(conn, ~p"/api/desktop/feed/electron/Dissonance-0.2.10-win-x64.exe"), 200) == "installer 0.2.10"
    end

    test "answers 404 for what was not published", %{conn: conn} do
      assert %{"error" => "no release"} = conn |> get(~p"/api/desktop/feed/electron/latest-mac.yml") |> json_response(404)
      assert %{"error" => "no release"} = conn |> get(~p"/api/desktop/feed/electron/nothing.exe") |> json_response(404)
      assert %{"error" => "no release"} = conn |> get(~p"/api/desktop/feed/toaster/latest.yml") |> json_response(404)
    end

    test "a manifest is only served under its updater name", %{conn: conn} do
      conn
      |> publish(%{"client" => "electron", "kind" => "manifest", "file" => file("secret-notes.yml", "x: 1")})
      |> json_response(201)

      assert %{"error" => "no release"} = conn |> get(~p"/api/desktop/feed/electron/secret-notes.yml") |> json_response(404)
    end
  end

  test "rejects bad versions, checksums and names", %{conn: conn} do
    assert %{"error" => "invalid release", "errors" => %{"version" => [_]}} = conn |> publish(%{"version" => "0.3"}) |> json_response(422)
    assert %{"error" => "checksum_mismatch"} = conn |> publish(%{"sha256" => String.duplicate("0", 64)}) |> json_response(422)
    assert %{"error" => "invalid_filename"} = conn |> publish(%{"file" => file("..\\evil.exe", "x")}) |> json_response(422)
    assert %{"error" => "invalid release"} = conn |> publish(%{"platform" => "amiga"}) |> json_response(422)
    assert %{"error" => "unknown platform"} = conn |> get(~p"/api/desktop/releases/native/latest?platform=amiga") |> json_response(422)
    assert %{"error" => "unknown client"} = conn |> get(~p"/api/desktop/releases/toaster") |> json_response(404)
  end
end
