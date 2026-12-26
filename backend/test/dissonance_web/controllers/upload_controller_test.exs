defmodule DissonanceWeb.UploadControllerTest do
  # Not async: the limits come from the environment, which is global.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.UploadLimits

  @mb 1_048_576

  setup do
    n = System.unique_integer([:positive])

    user =
      %User{}
      |> User.changeset(%{email: "upload_#{n}@example.com", google_sub: "upload_sub_#{n}", display_name: "Quem Envia"})
      |> Repo.insert!()

    {:ok, {token, _}} = Accounts.create_session(user)

    on_exit(fn ->
      System.delete_env("MAX_UPLOAD_BYTES")
      System.delete_env("MAX_IMAGE_UPLOAD_BYTES")
    end)

    %{user: user, conn: init_test_session(build_conn(), %{token: token})}
  end

  # A file on disk of exactly `bytes`, sent as the multipart field `file`.
  defp upload(bytes, filename, content_type) do
    path = Path.join(System.tmp_dir!(), "dissonance_upload_#{System.unique_integer([:positive])}")
    File.write!(path, :binary.copy(<<0>>, bytes))
    on_exit(fn -> File.rm(path) end)
    %Plug.Upload{path: path, filename: filename, content_type: content_type}
  end

  describe "the limits" do
    test "default to 10 MB for images and 25 MB for other files" do
      assert UploadLimits.image_max_bytes() == 10 * @mb
      assert UploadLimits.file_max_bytes() == 25 * @mb
      assert UploadLimits.max_bytes_for("image/png") == 10 * @mb
      assert UploadLimits.max_bytes_for("application/pdf") == 25 * @mb
    end

    test "come from the environment, and a bad value falls back to the default" do
      System.put_env("MAX_UPLOAD_BYTES", "2000000")
      System.put_env("MAX_IMAGE_UPLOAD_BYTES", "1000000")
      assert UploadLimits.file_max_bytes() == 2_000_000
      assert UploadLimits.image_max_bytes() == 1_000_000

      System.put_env("MAX_UPLOAD_BYTES", "lixo")
      assert UploadLimits.file_max_bytes() == 25 * @mb
    end

    test "an image can never be allowed more than a file" do
      System.put_env("MAX_UPLOAD_BYTES", "1000000")
      System.put_env("MAX_IMAGE_UPLOAD_BYTES", "5000000")
      assert UploadLimits.image_max_bytes() == 1_000_000
    end
  end

  describe "POST /api/upload — files" do
    test "a file within the limit is stored", %{conn: conn} do
      conn = post(conn, ~p"/api/upload", %{file: upload(1 * @mb, "doc.pdf", "application/pdf")})

      assert %{"attachment" => %{"filename" => "doc.pdf", "size" => size, "contentType" => "application/pdf"}} =
               json_response(conn, 200)

      assert size == 1 * @mb
    end

    test "a file over the limit is refused with 413 and says the limit", %{conn: conn} do
      System.put_env("MAX_UPLOAD_BYTES", "#{2 * @mb}")
      conn = post(conn, ~p"/api/upload", %{file: upload(2 * @mb + 1, "doc.pdf", "application/pdf")})

      assert %{"error" => "File exceeds maximum upload size", "maxBytes" => max, "kind" => "file"} =
               json_response(conn, 413)

      assert max == 2 * @mb
    end

    test "a file exactly at the limit is accepted", %{conn: conn} do
      System.put_env("MAX_UPLOAD_BYTES", "#{2 * @mb}")
      conn = post(conn, ~p"/api/upload", %{file: upload(2 * @mb, "doc.pdf", "application/pdf")})
      assert %{"attachment" => _} = json_response(conn, 200)
    end
  end

  describe "POST /api/upload — images" do
    test "an image over the image limit is refused even though a file of that size would fit", %{conn: conn} do
      System.put_env("MAX_IMAGE_UPLOAD_BYTES", "#{1 * @mb}")
      big = 1 * @mb + 1

      assert %{"kind" => "image", "maxBytes" => max} =
               conn |> post(~p"/api/upload", %{file: upload(big, "foto.gif", "image/gif")}) |> json_response(413)

      assert max == 1 * @mb

      # The same size as a non-image is fine.
      assert %{"attachment" => _} =
               conn |> post(~p"/api/upload", %{file: upload(big, "dados.zip", "application/zip")}) |> json_response(200)
    end

    test "an image within the limit is accepted", %{conn: conn} do
      conn = post(conn, ~p"/api/upload", %{file: upload(1024, "foto.gif", "image/gif")})
      assert %{"attachment" => %{"contentType" => "image/gif"}} = json_response(conn, 200)
    end
  end

  describe "trying to get around the front end" do
    test "a request announcing a huge body is refused before it is read", %{conn: conn} do
      conn =
        conn
        |> put_req_header("content-length", "#{UploadLimits.request_max_bytes() + 1}")
        |> post(~p"/api/upload", %{file: upload(10, "a.pdf", "application/pdf")})

      assert %{"error" => "File exceeds maximum upload size"} = json_response(conn, 413)
    end

    test "a refused file leaves nothing stored", %{conn: conn} do
      dir = Path.expand("priv/static/uploads")
      before = if File.dir?(dir), do: length(File.ls!(dir)), else: 0

      System.put_env("MAX_UPLOAD_BYTES", "#{1 * @mb}")
      conn |> post(~p"/api/upload", %{file: upload(1 * @mb + 1, "x.pdf", "application/pdf")}) |> json_response(413)

      assert (if File.dir?(dir), do: length(File.ls!(dir)), else: 0) == before
    end

    test "an unsupported type is still refused", %{conn: conn} do
      conn = post(conn, ~p"/api/upload", %{file: upload(10, "run.exe", "application/x-msdownload")})
      assert %{"error" => "Unsupported file type"} = json_response(conn, 422)
    end

    test "compressed archives go through, under the type each browser gives them", %{conn: conn} do
      for {name, type, ext} <- [
            {"a.rar", "application/x-rar-compressed", ".rar"},
            {"a.rar", "application/vnd.rar", ".rar"},
            {"a.7z", "application/x-7z-compressed", ".7z"},
            {"a.zip", "application/x-zip-compressed", ".zip"},
            {"a.tar.gz", "application/gzip", ".gz"}
          ] do
        conn = post(conn, ~p"/api/upload", %{file: upload(10, name, type)})
        assert %{"attachment" => %{"url" => url, "filename" => ^name}} = json_response(conn, 200)
        assert String.ends_with?(url, ext), "#{type}: #{url}"
      end
    end

    test "the size a message carries is checked again, with the limit of its kind" do
      alias Dissonance.Messaging.Attachment

      attrs = fn size, type ->
        %{
          "url" => "/uploads/a",
          "filename" => "a",
          "size" => size,
          "content_type" => type,
          "message_id" => Ecto.UUID.generate()
        }
      end

      refute Attachment.changeset(%Attachment{}, attrs.(10 * @mb + 1, "image/png")).valid?
      assert Attachment.changeset(%Attachment{}, attrs.(10 * @mb + 1, "application/pdf")).valid?
      refute Attachment.changeset(%Attachment{}, attrs.(25 * @mb + 1, "application/pdf")).valid?
      refute Attachment.changeset(%Attachment{}, attrs.(0, "application/pdf")).valid?
    end
  end

  describe "a stored file never runs as a page" do
    test "the extension comes from the accepted type, not from the name sent", %{conn: conn} do
      conn1 = post(conn, ~p"/api/upload", %{file: upload(10, "pwn.html", "application/octet-stream")})
      assert %{"attachment" => %{"url" => url1, "filename" => "pwn.html"}} = json_response(conn1, 200)
      assert String.ends_with?(url1, ".bin")

      conn2 = post(conn, ~p"/api/upload", %{file: upload(10, "notes.html", "text/plain")})
      assert %{"attachment" => %{"url" => url2}} = json_response(conn2, 200)
      assert String.ends_with?(url2, ".txt")
    end

    test "SVG is refused", %{conn: conn} do
      conn = post(conn, ~p"/api/upload", %{file: upload(10, "x.svg", "image/svg+xml")})
      assert %{"error" => "Unsupported file type"} = json_response(conn, 422)
    end

    test "every accepted type has its own extension" do
      for type <- Dissonance.Messaging.Attachment.allowed_content_types(), type != "application/octet-stream" do
        refute Dissonance.Storage.extension_for(type) == ".bin", type
      end
    end

    test "files are served sandboxed, without sniffing; anything but media downloads" do
      dir = Path.expand("priv/static/uploads")
      File.mkdir_p!(dir)
      page = "test_#{System.unique_integer([:positive])}.html"
      picture = "test_#{System.unique_integer([:positive])}.png"
      File.write!(Path.join(dir, page), "<script>alert(1)</script>")
      File.write!(Path.join(dir, picture), <<137, 80, 78, 71>>)
      on_exit(fn -> Enum.each([page, picture], &File.rm(Path.join(dir, &1))) end)

      # An old upload stored as a page (before the extension came from the type).
      conn = get(build_conn(), "/uploads/#{page}")
      assert conn.status == 200
      assert get_resp_header(conn, "x-content-type-options") == ["nosniff"]
      assert [csp] = get_resp_header(conn, "content-security-policy")
      assert csp =~ "sandbox" and csp =~ "default-src 'none'"
      assert get_resp_header(conn, "content-disposition") == ["attachment"]

      conn = get(build_conn(), "/uploads/#{picture}")
      assert conn.status == 200
      assert get_resp_header(conn, "content-disposition") == []
      assert get_resp_header(conn, "x-content-type-options") == ["nosniff"]
    end
  end

  test "an anonymous request is refused" do
    conn = post(build_conn(), ~p"/api/upload", %{file: upload(10, "a.pdf", "application/pdf")})
    assert conn.status in [401, 403]
  end
end
