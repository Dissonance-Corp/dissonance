defmodule Dissonance.PrivateAttachmentsTest do
  # Not async: flips SIGNED_ATTACHMENTS and writes into the real uploads folder.
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.{Accounts, AttachmentLinks, DirectMessaging, Gifs, Messaging, PrivateAttachments, Servers, UploadSweeper}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.DirectMessaging.DirectMessage
  alias Dissonance.Messaging.Attachment
  alias Dissonance.Reports.Report

  @uploads Path.expand("priv/static/uploads")

  setup do
    System.put_env("SIGNED_ATTACHMENTS", "true")
    on_exit(fn -> System.delete_env("SIGNED_ATTACHMENTS") end)

    # Files this test creates in the real folder, listed one per line in `made` and removed
    # afterwards (a file, not ETS: the test process is gone when on_exit runs).
    made = Path.join(System.tmp_dir!(), "made_#{System.unique_integer([:positive])}")
    File.write!(made, "")

    on_exit(fn ->
      made |> File.read!() |> String.split("
", trim: true) |> Enum.each(&File.rm/1)
      File.rm(made)
    end)

    %{made: made}
  end

  # A server-made public upload with `bytes`, in the real uploads folder.
  defp upload!(made, bytes \\ "png bytes") do
    name = Ecto.UUID.generate() <> ".png"
    path = Path.join(@uploads, name)
    File.mkdir_p!(@uploads)
    File.write!(path, bytes)
    File.write!(made, path <> "
", [:append])
    "/uploads/" <> name
  end

  defp track(made, url), do: File.write!(made, disk(url) <> "
", [:append])

  defp disk(url), do: Path.join(@uploads, String.replace_prefix(AttachmentLinks.path_of(url), "/uploads/", ""))

  defp user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "pa_#{n}@example.com", google_sub: "pa_sub_#{n}", display_name: "Ana"})
    |> Repo.insert!()
  end

  defp as(user) do
    {:ok, {token, _}} = Accounts.create_session(user)
    build_conn() |> put_req_header("authorization", "Bearer " <> token)
  end

  defp attachment(url), do: %{"url" => url, "filename" => "f.png", "size" => 9, "contentType" => "image/png"}

  describe "claim/1" do
    test "gives a public upload a new private name for the same bytes, leaving the original", %{made: made} do
      public = upload!(made)
      private = PrivateAttachments.claim(public)
      track(made, private)

      assert private =~ ~r|\A/uploads/a/[0-9a-f-]{36}\.png\z|
      assert File.read!(disk(private)) == "png bytes"
      assert File.exists?(disk(public)), "the original stays (it may be someone's avatar)"

      # A client re-sending what it got: the plain path.
      assert PrivateAttachments.claim(AttachmentLinks.sign(private)) == private
      # Not ours or not there: unchanged, for the changeset to judge.
      missing = "/uploads/#{Ecto.UUID.generate()}.png"
      assert PrivateAttachments.claim(missing) == missing
      assert PrivateAttachments.claim("https://example.com/x.png") == "https://example.com/x.png"
    end

    test "does nothing while SIGNED_ATTACHMENTS is off", %{made: made} do
      System.delete_env("SIGNED_ATTACHMENTS")
      public = upload!(made)
      assert PrivateAttachments.claim(public) == public
    end
  end

  describe "sending messages" do
    test "a channel attachment is stored private and goes out signed", %{made: made} do
      owner = user()
      {:ok, server} = Servers.create_server(owner, %{name: "Private Test"})
      channel = Repo.get_by!(Channel, server_id: server.id, type: "text")
      public = upload!(made)

      {:ok, msg} = Messaging.create_message(%{content: "", channel_id: channel.id, author_id: owner.id, attachments: [attachment(public)]})
      [att] = msg.attachments
      track(made, att.url)
      assert AttachmentLinks.private?(att.url)

      [out] = as(owner) |> get("/api/channels/#{channel.id}/messages") |> json_response(200) |> Map.fetch!("messages")
      [%{"url" => link}] = out["attachments"]
      assert build_conn() |> get(link) |> response(200) == "png bytes"
      assert build_conn() |> get(att.url) |> json_response(403)
    end

    test "a DM attachment too, and the conversation still loads", %{made: made} do
      a = user()
      b = user()
      :ok = Dissonance.DataCase.befriend(a, b)
      {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
      public = upload!(made)

      {:ok, msg} = DirectMessaging.create_message(conv.id, a, %{attachments: [Map.put(attachment(public), "id", Ecto.UUID.generate())]})
      [%{"url" => stored}] = Repo.reload!(msg).attachments
      track(made, stored)
      assert AttachmentLinks.private?(stored)

      [out] = as(b) |> get("/api/dm/#{conv.id}/messages") |> json_response(200) |> Map.fetch!("messages")
      [%{"url" => link}] = out["attachments"]
      assert build_conn() |> get(link) |> response(200) == "png bytes"
    end
  end

  # The attachment's id, sent to every reader, is the original upload's name (2026-12-02
  # audit, uploads/attachment-id-names-public-original).
  describe "the public original" do
    test "goes once the message is saved: the id a reader got opens nothing unsigned", %{made: made} do
      owner = user()
      {:ok, server} = Servers.create_server(owner, %{name: "Private Test"})
      channel = Repo.get_by!(Channel, server_id: server.id, type: "text")
      public = upload!(made)
      id = public |> Path.basename() |> Path.rootname()

      {:ok, msg} =
        Messaging.create_message(%{content: "", channel_id: channel.id, author_id: owner.id, attachments: [Map.put(attachment(public), "id", id)]})

      [att] = msg.attachments
      track(made, att.url)

      [out] = as(owner) |> get("/api/channels/#{channel.id}/messages") |> json_response(200) |> Map.fetch!("messages")
      [%{"id" => ^id, "url" => link}] = out["attachments"]
      assert build_conn() |> get(link) |> response(200) == "png bytes"

      # Later, with no session or signature (a member kicked since, say).
      refute File.exists?(disk(public))
      refute build_conn() |> get("/uploads/" <> id <> Path.extname(att.url)) |> Map.get(:status) == 200
    end

    test "goes for a DM too, plain or encrypted", %{made: made} do
      a = user()
      b = user()
      :ok = Dissonance.DataCase.befriend(a, b)
      {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
      plain = upload!(made)

      {:ok, dm} = DirectMessaging.create_message(conv.id, a, %{attachments: [attachment(plain)]})
      [%{"url" => stored}] = Repo.reload!(dm).attachments
      track(made, stored)
      refute File.exists?(disk(plain))

      # An encrypted conversation: its files are opaque `.bin` uploads.
      device = fn user ->
        {:ok, {_token, session}} = Accounts.create_session(user)
        {:ok, device} = Dissonance.E2ee.register_device(user, session.id, :crypto.strong_rand_bytes(32))
        device
      end

      {a_pc, b_pc} = {device.(a), device.(b)}

      {:ok, _} =
        Dissonance.E2ee.Conversations.enable(conv.id, a_pc, %{generation: 0, epoch: 1, group_info: "info", welcome: "welcome", devices: [b_pc.id]})

      sealed = "/uploads/#{Ecto.UUID.generate()}.bin"
      File.write!(disk(sealed), "ciphertext")
      track(made, sealed)

      {:ok, %{event: %{message: message}}} =
        Dissonance.E2ee.Conversations.append(conv.id, a, a_pc, "message", %{generation: 0, epoch: 1, data: "ciphertext", attachments: [sealed]})

      [%{"url" => stored}] = message.attachments
      track(made, stored)
      assert AttachmentLinks.private?(stored)
      refute File.exists?(disk(sealed))
    end

    test "stays while something else refers to it (someone's avatar)", %{made: made} do
      owner = user()
      {:ok, server} = Servers.create_server(owner, %{name: "Private Test"})
      channel = Repo.get_by!(Channel, server_id: server.id, type: "text")
      public = upload!(made)
      user() |> Ecto.Changeset.change(avatar_url: public) |> Repo.update!()

      {:ok, msg} = Messaging.create_message(%{content: "", channel_id: channel.id, author_id: owner.id, attachments: [attachment(public)]})
      [att] = msg.attachments
      track(made, att.url)
      assert File.exists?(disk(public))
    end
  end

  describe "re-sending a private file" do
    # A channel message by `owner` with one private attachment; the private path.
    defp private_in_channel!(made, owner) do
      {:ok, server} = Servers.create_server(owner, %{name: "Files"})
      channel = Repo.get_by!(Channel, server_id: server.id, type: "text")
      {:ok, msg} = Messaging.create_message(%{content: "", channel_id: channel.id, author_id: owner.id, attachments: [attachment(upload!(made))]})
      [att] = msg.attachments
      track(made, att.url)
      {server, channel, att.url}
    end

    test "someone who can no longer read it cannot attach it to keep getting links", %{made: made} do
      owner = user()
      {_server, _channel, private} = private_in_channel!(made, owner)

      # Someone outside that server (a member kicked since, say) who kept the path.
      outsider = user()
      {:ok, own} = Servers.create_server(outsider, %{name: "Mine"})
      own_channel = Repo.get_by!(Channel, server_id: own.id, type: "text")

      {:ok, msg} =
        Messaging.create_message(%{
          content: "look",
          channel_id: own_channel.id,
          author_id: outsider.id,
          attachments: [attachment(AttachmentLinks.sign(private))]
        })

      assert msg.attachments == [], "the private file is dropped"

      links = as(outsider) |> post("/api/attachments/links", %{urls: [private]}) |> json_response(200)
      assert links["links"] == %{}, "and no fresh link comes out of it"
    end

    test "someone who can read it forwards it, to a channel or a DM", %{made: made} do
      owner = user()
      {_server, channel, private} = private_in_channel!(made, owner)

      {:ok, again} =
        Messaging.create_message(%{content: "", channel_id: channel.id, author_id: owner.id, attachments: [attachment(private)]})

      assert [%{url: ^private}] = again.attachments

      friend = user()
      :ok = Dissonance.DataCase.befriend(owner, friend)
      {:ok, conv} = DirectMessaging.open_conversation(owner.id, friend.id)

      {:ok, dm} =
        DirectMessaging.create_message(conv.id, owner, %{attachments: [Map.put(attachment(private), "id", Ecto.UUID.generate())]})

      assert [%{"url" => ^private}] = Repo.reload!(dm).attachments
    end

    test "a DM, plain or encrypted, drops a private file its sender cannot read", %{made: made} do
      owner = user()
      {_server, _channel, private} = private_in_channel!(made, owner)

      a = user()
      b = user()
      :ok = Dissonance.DataCase.befriend(a, b)
      {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
      file = Map.put(attachment(private), "id", Ecto.UUID.generate())

      {:ok, dm} = DirectMessaging.create_message(conv.id, a, %{content: "x", attachments: [file]})
      assert Repo.reload!(dm).attachments == []

      assert Dissonance.E2ee.Attachments.claim([file], a) == []
      assert [_] = Dissonance.E2ee.Attachments.claim([file], owner)
    end
  end

  describe "GIFs from the server library" do
    test "a signed link in a message's text or a favorite becomes a public copy", %{made: made} do
      private = PrivateAttachments.claim(upload!(made, "gif bytes"))
      track(made, private)
      link = AttachmentLinks.sign(private)

      text = PrivateAttachments.publicize("look https://chat.example.com#{link} and #{link}")
      [abs, rel] = Regex.scan(~r|\S*/uploads/[0-9a-f-]{36}\.png|, text) |> Enum.map(&hd/1)
      for url <- [abs, rel], do: track(made, URI.parse(url).path)
      assert String.starts_with?(abs, "https://chat.example.com/uploads/")
      assert File.read!(disk(URI.parse(rel).path)) == "gif bytes"

      # Not a valid signature: left as it is.
      forged = String.replace(link, ~r/s=[^&]+$/, "s=AAAAAAAAAAAAAAAAAAAAAA")
      assert PrivateAttachments.publicize(forged) == forged

      me = user()
      {:ok, fav} = Gifs.add_favorite(me.id, %{"url" => link, "preview_url" => link})
      track(made, fav.url)
      track(made, fav.preview_url)
      assert fav.url =~ ~r|\A/uploads/[0-9a-f-]{36}\.png\z|
      assert File.exists?(disk(fav.url))
    end
  end

  describe "backfill/0" do
    test "earlier channel messages, DMs and report copies get private copies, once", %{made: made} do
      owner = user()
      other = user()
      {:ok, server} = Servers.create_server(owner, %{name: "Backfill Test"})
      channel = Repo.get_by!(Channel, server_id: server.id, type: "text")
      :ok = Dissonance.DataCase.befriend(owner, other)
      {:ok, conv} = DirectMessaging.open_conversation(owner.id, other.id)

      # Written as before the feature: plain public paths.
      System.delete_env("SIGNED_ATTACHMENTS")
      ch_file = upload!(made)
      dm_file = upload!(made)
      {:ok, ch_msg} = Messaging.create_message(%{content: "", channel_id: channel.id, author_id: owner.id, attachments: [attachment(ch_file)]})
      {:ok, dm_msg} = DirectMessaging.create_message(conv.id, owner, %{attachments: [Map.put(attachment(dm_file), "id", Ecto.UUID.generate())]})

      report =
        Repo.insert!(%Report{
          reporter_id: other.id,
          reported_id: owner.id,
          conversation_id: conv.id,
          message_id: dm_msg.id,
          reason: "spam",
          messages: [%{"id" => dm_msg.id, "content" => "", "attachments" => [attachment(dm_file)]}]
        })

      System.put_env("SIGNED_ATTACHMENTS", "true")
      assert {:ok, %{attachments: 1, dms: 1, reports: 1}} = PrivateAttachments.backfill()
      assert {:ok, %{attachments: 0, dms: 0, reports: 0}} = PrivateAttachments.backfill()

      [%Attachment{url: ch_private}] = Repo.preload(ch_msg, :attachments, force: true).attachments
      [%{"url" => dm_private}] = Repo.get!(DirectMessage, dm_msg.id).attachments
      [%{"attachments" => [%{"url" => report_private}]}] = Repo.get!(Report, report.id).messages
      for url <- [ch_private, dm_private, report_private], do: track(made, url)

      assert AttachmentLinks.private?(ch_private) and AttachmentLinks.private?(dm_private) and AttachmentLinks.private?(report_private)
      assert File.read!(disk(dm_private)) == "png bytes"

      # Everything still loads through the app (each column kept its type).
      assert [_] = as(other) |> get("/api/dm/#{conv.id}/messages") |> json_response(200) |> Map.fetch!("messages")
      assert [_] = as(owner) |> get("/api/channels/#{channel.id}/messages") |> json_response(200) |> Map.fetch!("messages")
    end
  end

  test "the sweeper also clears private copies nothing refers to" do
    dir = Path.join(System.tmp_dir!(), "sweep_a_#{System.unique_integer([:positive])}")
    File.mkdir_p!(Path.join(dir, "a"))
    on_exit(fn -> File.rm_rf!(dir) end)

    old = System.os_time(:second) - 30 * 86_400
    orphan = "a/#{Ecto.UUID.generate()}.png"
    kept = "a/#{Ecto.UUID.generate()}.png"

    for name <- [orphan, kept] do
      File.write!(Path.join(dir, name), "x")
      File.touch!(Path.join(dir, name), old)
    end

    owner = user()
    {:ok, server} = Servers.create_server(owner, %{name: "Sweep Private"})
    channel = Repo.get_by!(Channel, server_id: server.id, type: "text")
    # Stored as it is on disk (a message can't take a private path its sender never read).
    {:ok, msg} = Messaging.create_message(%{content: "x", channel_id: channel.id, author_id: owner.id})

    %Attachment{}
    |> Attachment.changeset(Map.put(attachment("/uploads/" <> kept), "message_id", msg.id))
    |> Repo.insert!()

    assert {:ok, %{deleted: 1}} = UploadSweeper.run_once(dir: dir, mode: :delete)
    refute File.exists?(Path.join(dir, orphan))
    assert File.exists?(Path.join(dir, kept))
  end
end
