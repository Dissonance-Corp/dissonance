defmodule DissonanceWeb.AttachmentLinksTest do
  # Not async: writes a file into the real uploads folder.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.{Accounts, AttachmentLinks, DirectMessaging, Servers}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.DirectMessaging.DirectMessage
  alias Dissonance.Messaging.{Attachment, Message}

  @day 86_400

  defp user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "al_#{n}@example.com", google_sub: "al_sub_#{n}", display_name: "Ana"})
    |> Repo.insert!()
  end

  defp as(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> put_req_header("authorization", "Bearer " <> token)
  end

  defp private_path, do: "/uploads/a/#{Ecto.UUID.generate()}.png"

  # A channel message with one attachment at `url`, inserted directly (the changeset only
  # takes `/uploads/<file>` until files are moved into `a/` when sent).
  defp channel_message(owner, url, opts \\ []) do
    {:ok, server} = Servers.create_server(owner, %{name: "Links Test"})
    channel = Repo.get_by!(Channel, server_id: server.id, type: "text")

    msg =
      Repo.insert!(%Message{
        channel_id: channel.id,
        author_id: owner.id,
        content: "look",
        deleted: Keyword.get(opts, :deleted, false)
      })

    Repo.insert!(%Attachment{message_id: msg.id, url: url, filename: "f.png", size: 1, content_type: "image/png"})
    %{server: server, channel: channel, message: msg}
  end

  describe "AttachmentLinks" do
    test "signs only private paths; the link lives 24 to 48 hours and is the same all day" do
      path = private_path()
      now = 1_800_000_000

      assert AttachmentLinks.sign("/uploads/x.png", now) == "/uploads/x.png"
      assert AttachmentLinks.sign("https://example.com/a.png", now) == "https://example.com/a.png"
      assert AttachmentLinks.sign(nil, now) == nil

      link = AttachmentLinks.sign(path, now)
      %{"e" => e, "s" => s} = link |> URI.parse() |> Map.get(:query) |> URI.decode_query()
      e = String.to_integer(e)

      assert e - now > @day and e - now <= 2 * @day
      assert AttachmentLinks.sign(path, now + 60) == link, "stable within the day"
      assert AttachmentLinks.sign(link, now) == link, "re-signing a link gives the same link"

      assert AttachmentLinks.valid?(path, e, s, now)
      refute AttachmentLinks.valid?(path, e, s, e), "expired"
      refute AttachmentLinks.valid?(private_path(), e, s, now), "another file"
      refute AttachmentLinks.valid?(path, e + @day, s, now), "a longer expiry"
      refute AttachmentLinks.valid?(path, "soon", s, now)
    end
  end

  describe "serving /uploads/a/" do
    setup do
      name = "#{Ecto.UUID.generate()}.png"
      dir = Path.expand("priv/static/uploads/a")
      File.mkdir_p!(dir)
      File.write!(Path.join(dir, name), "png bytes")
      on_exit(fn -> File.rm(Path.join(dir, name)) end)
      %{path: "/uploads/a/" <> name}
    end

    test "only with a valid link, cached privately until it expires", %{path: path} do
      conn = get(build_conn(), AttachmentLinks.sign(path))
      assert conn.status == 200
      assert conn.resp_body == "png bytes"
      assert [cc] = get_resp_header(conn, "cache-control")
      assert cc =~ ~r/\Aprivate, max-age=\d+\z/

      assert %{"error" => "link_expired"} = build_conn() |> get(path) |> json_response(403)

      tampered = String.replace(AttachmentLinks.sign(path), ~r/s=[^&]+/, "s=AAAAAAAAAAAAAAAAAAAAAA")
      assert build_conn() |> get(tampered) |> json_response(403)

      past = AttachmentLinks.sign(path, System.os_time(:second) - 3 * @day)
      assert build_conn() |> get(past) |> json_response(403)
    end

    # `Plug.Static` decodes the path before it opens the file: `%61` is `a`.
    test "another spelling of the folder is the same folder, and never opens", %{path: path} do
      "/uploads/a/" <> name = path
      "?" <> query = String.replace_prefix(AttachmentLinks.sign(path), path, "")

      spellings = [
        "/uploads/%61/" <> name,
        "/uploads/%41/" <> name,
        "/uploads/A/" <> name,
        "/uploads/a./" <> name,
        "/uploads/a%20/" <> name,
        "/uploads/%61/" <> String.replace(name, ".", "%2E"),
        "/uploads//a/" <> name
      ]

      for spelling <- spellings do
        assert %{"error" => "link_expired"} = build_conn() |> get(spelling) |> json_response(403), spelling
        # Not even with the signature of the real path.
        assert build_conn() |> get(spelling <> "?" <> query) |> json_response(403), spelling
      end
    end

    test "the rest of /uploads is still served without a link" do
      name = "#{Ecto.UUID.generate()}.png"
      dir = Path.expand("priv/static/uploads")
      File.write!(Path.join(dir, name), "public bytes")
      on_exit(fn -> File.rm(Path.join(dir, name)) end)

      assert build_conn() |> get("/uploads/" <> name) |> response(200) == "public bytes"
      assert build_conn() |> get("/uploads/" <> String.replace(name, ".", "%2E")) |> response(200) == "public bytes"
      # A folder that only starts like the private one is another folder.
      assert build_conn() |> get("/uploads/ab/" <> name) |> response(404)
    end
  end

  describe "messages carry signed links" do
    test "channel messages (REST), private files only", %{conn: _} do
      owner = user()
      private = private_path()
      %{channel: channel} = channel_message(owner, private)

      Repo.insert!(%Attachment{
        message_id: Repo.insert!(%Message{channel_id: channel.id, author_id: owner.id, content: "old"}).id,
        url: "/uploads/old.png",
        filename: "o.png",
        size: 1,
        content_type: "image/png"
      })

      urls =
        as(owner)
        |> get("/api/channels/#{channel.id}/messages")
        |> json_response(200)
        |> Map.fetch!("messages")
        |> Enum.flat_map(& &1["attachments"])
        |> Enum.map(& &1["url"])

      assert "/uploads/old.png" in urls
      assert Enum.any?(urls, &String.starts_with?(&1, private <> "?e="))
    end

    test "direct messages" do
      a = user()
      b = user()
      :ok = Dissonance.DataCase.befriend(a, b)
      {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
      private = private_path()

      Repo.insert!(%DirectMessage{
        conversation_id: conv.id,
        author_id: a.id,
        attachments: [%{"id" => Ecto.UUID.generate(), "url" => private, "filename" => "f.png", "size" => 1, "contentType" => "image/png"}]
      })

      [msg] = as(b) |> get("/api/dm/#{conv.id}/messages") |> json_response(200) |> Map.fetch!("messages")
      assert [%{"url" => url}] = msg["attachments"]
      assert String.starts_with?(url, private <> "?e=")
    end
  end

  describe "POST /api/attachments/links" do
    test "fresh links only for files of live messages the person can read" do
      owner = user()
      member = user()
      stranger = user()

      readable = private_path()
      %{server: server} = channel_message(owner, readable)
      {:ok, _} = Servers.add_member(server, member)

      gone = private_path()
      channel_message(owner, gone, deleted: true)

      old_link = AttachmentLinks.sign(readable, System.os_time(:second) - 3 * @day)
      body = %{urls: [old_link, gone, "/uploads/public.png", private_path()]}

      assert %{"links" => links} = as(member) |> post("/api/attachments/links", body) |> json_response(200)
      assert Map.keys(links) == [old_link]
      assert links[old_link] == AttachmentLinks.sign(readable)

      assert %{"links" => %{}} = as(stranger) |> post("/api/attachments/links", body) |> json_response(200)
    end

    test "DM files only for its participants" do
      a = user()
      b = user()
      :ok = Dissonance.DataCase.befriend(a, b)
      {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
      private = private_path()

      Repo.insert!(%DirectMessage{
        conversation_id: conv.id,
        author_id: a.id,
        attachments: [%{"id" => Ecto.UUID.generate(), "url" => private, "filename" => "f.png", "size" => 1, "contentType" => "image/png"}]
      })

      assert %{"links" => %{^private => _}} = as(b) |> post("/api/attachments/links", %{urls: [private]}) |> json_response(200)
      assert %{"links" => %{}} = as(user()) |> post("/api/attachments/links", %{urls: [private]}) |> json_response(200)
    end

    test "needs a session and a short list" do
      assert build_conn() |> post("/api/attachments/links", %{urls: []}) |> json_response(401)
      too_many = for _ <- 1..101, do: private_path()
      assert as(user()) |> post("/api/attachments/links", %{urls: too_many}) |> json_response(400)
    end
  end
end
