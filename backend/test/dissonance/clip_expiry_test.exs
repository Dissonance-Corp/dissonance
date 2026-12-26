defmodule Dissonance.ClipExpiryTest do
  use Dissonance.DataCase, async: false

  alias Dissonance.{ClipExpiry, Messaging}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.Messaging.Attachment
  alias Dissonance.Servers.Server

  setup do
    n = System.unique_integer([:positive])
    user = Repo.insert!(User.changeset(%User{}, %{email: "clip#{n}@example.com", google_sub: "clip#{n}", display_name: "Ana"}))
    server = Repo.insert!(Server.changeset(%Server{}, %{name: "Servidor", owner_id: user.id}))
    channel = Repo.insert!(Channel.changeset(%Channel{}, %{name: "geral", type: "text", server_id: server.id}))
    dir = Path.join(System.tmp_dir!(), "clip-expiry-#{n}")
    File.mkdir_p!(Path.join(dir, "a"))
    on_exit(fn -> File.rm_rf!(dir) end)
    %{user: user, channel: channel, dir: dir}
  end

  defp send_clip(user, channel, dir, extra) do
    id = Ecto.UUID.generate()
    File.write!(Path.join(dir, "#{id}.webm"), "clip")
    attachment = Map.merge(%{"id" => id, "url" => "/uploads/#{id}.webm", "filename" => "clipe.webm", "size" => 4, "content_type" => "video/webm"}, extra)
    {:ok, msg} = Messaging.create_message(%{content: "🎬 Clipe", channel_id: channel.id, author_id: user.id, attachments: [attachment]})
    {msg, id}
  end

  test "a clip gets one day, set by the server", %{user: user, channel: channel, dir: dir} do
    {msg, _} = send_clip(user, channel, dir, %{"expires" => "1d", "expires_at" => "2099-01-01T00:00:00Z"})
    [att] = msg.attachments
    seconds = DateTime.diff(att.expires_at, DateTime.utc_now())
    assert seconds in (86_400 - 10)..86_400
  end

  test "other values and ordinary files never expire", %{user: user, channel: channel, dir: dir} do
    {msg, _} = send_clip(user, channel, dir, %{"expires" => "999d"})
    assert [%{expires_at: nil}] = msg.attachments
    {msg, _} = send_clip(user, channel, dir, %{})
    assert [%{expires_at: nil}] = msg.attachments
  end

  test "after its day the file and the attachment go; the message and the others stay", %{user: user, channel: channel, dir: dir} do
    {clip, clip_id} = send_clip(user, channel, dir, %{"expires" => "1d"})
    {_kept, kept_id} = send_clip(user, channel, dir, %{})

    # Not yet.
    assert {:ok, 0} = ClipExpiry.run_once(dir: dir)
    assert File.exists?(Path.join(dir, "#{clip_id}.webm"))

    tomorrow = DateTime.add(DateTime.utc_now(), 86_401, :second)
    assert {:ok, 1} = ClipExpiry.run_once(dir: dir, now: tomorrow)
    refute File.exists?(Path.join(dir, "#{clip_id}.webm"))
    assert File.exists?(Path.join(dir, "#{kept_id}.webm"))
    refute Repo.get(Attachment, clip_id)
    assert Repo.get(Attachment, kept_id)
    assert Repo.get(Dissonance.Messaging.Message, clip.id)
  end

  defp tomorrow, do: DateTime.add(DateTime.utc_now(), 86_401, :second)

  defp upload(dir, ext) do
    id = Ecto.UUID.generate()
    File.write!(Path.join(dir, "#{id}.#{ext}"), "bytes")
    id
  end

  defp clip_of(user, channel, attachment) do
    base = %{"filename" => "x.webp", "size" => 5, "content_type" => "image/webp", "expires" => "1d"}
    {:ok, msg} = Messaging.create_message(%{content: "x", channel_id: channel.id, author_id: user.id, attachments: [Map.merge(base, attachment)]})
    msg
  end

  # Whoever sends the message picks the file and says it expires: a clip must never take a
  # file that something else uses.
  describe "a clip that points at someone else's file" do
    test "an avatar attached as a clip stays", %{user: user, channel: channel, dir: dir} do
      avatar = upload(dir, "webp")
      Repo.update_all(from(u in User, where: u.id == ^user.id), set: [avatar_url: "/uploads/#{avatar}.webp"])

      msg = clip_of(user, channel, %{"url" => "/uploads/#{avatar}.webp"})
      [att] = msg.attachments

      assert {:ok, 1} = ClipExpiry.run_once(dir: dir, now: tomorrow())
      refute Repo.get(Attachment, att.id)
      assert File.exists?(Path.join(dir, "#{avatar}.webp"))
    end

    test "a file of another message stays, and so does that message's attachment", %{user: user, channel: channel, dir: dir} do
      {_msg, file} = send_clip(user, channel, dir, %{})

      # Without an id of its own: the same file, on a second message, as a clip.
      clip_of(user, channel, %{"url" => "/uploads/#{file}.webm", "content_type" => "video/webm"})

      assert {:ok, 1} = ClipExpiry.run_once(dir: dir, now: tomorrow())
      assert File.exists?(Path.join(dir, "#{file}.webm"))
      assert Repo.get(Attachment, file)
    end

    test "the id of another upload is not accepted as the attachment's", %{user: user, channel: channel, dir: dir} do
      own = upload(dir, "webp")
      other = upload(dir, "webp")

      msg = clip_of(user, channel, %{"id" => other, "url" => "/uploads/#{own}.webp"})
      [att] = msg.attachments
      assert att.id != other

      assert {:ok, 1} = ClipExpiry.run_once(dir: dir, now: tomorrow())
      refute File.exists?(Path.join(dir, "#{own}.webp"))
      assert File.exists?(Path.join(dir, "#{other}.webp"))
    end

    test "an attachment saved with another upload's id leaves that upload while it is in use", %{user: user, channel: channel, dir: dir} do
      own = upload(dir, "webp")
      avatar = upload(dir, "webp")
      Repo.update_all(from(u in User, where: u.id == ^user.id), set: [avatar_url: "/uploads/#{avatar}.webp"])
      {:ok, msg} = Messaging.create_message(%{content: "x", channel_id: channel.id, author_id: user.id})

      # As a message sent before the id was checked could have left it.
      Repo.insert!(%Attachment{
        id: avatar,
        url: "/uploads/#{own}.webp",
        filename: "x.webp",
        size: 5,
        content_type: "image/webp",
        message_id: msg.id,
        expires_at: DateTime.truncate(DateTime.utc_now(), :second)
      })

      assert {:ok, 1} = ClipExpiry.run_once(dir: dir, now: tomorrow())
      refute File.exists?(Path.join(dir, "#{own}.webp"))
      assert File.exists?(Path.join(dir, "#{avatar}.webp"))
    end

    test "a private clip takes its private file and the upload it came from", %{user: user, channel: channel, dir: dir} do
      id = upload(dir, "webm")
      private = Ecto.UUID.generate()
      File.write!(Path.join([dir, "a", "#{private}.webm"]), "bytes")
      {:ok, msg} = Messaging.create_message(%{content: "x", channel_id: channel.id, author_id: user.id})

      Repo.insert!(%Attachment{
        id: id,
        url: "/uploads/a/#{private}.webm",
        filename: "clipe.webm",
        size: 5,
        content_type: "video/webm",
        message_id: msg.id,
        expires_at: DateTime.truncate(DateTime.utc_now(), :second)
      })

      assert {:ok, 1} = ClipExpiry.run_once(dir: dir, now: tomorrow())
      refute File.exists?(Path.join([dir, "a", "#{private}.webm"]))
      refute File.exists?(Path.join(dir, "#{id}.webm"))
    end

    test "a private file attached again as a clip stays for the message that had it", %{user: user, channel: channel, dir: dir} do
      private = Ecto.UUID.generate()
      File.write!(Path.join([dir, "a", "#{private}.webm"]), "bytes")
      {:ok, first} = Messaging.create_message(%{content: "x", channel_id: channel.id, author_id: user.id})
      {:ok, second} = Messaging.create_message(%{content: "y", channel_id: channel.id, author_id: user.id})
      row = %Attachment{url: "/uploads/a/#{private}.webm", filename: "v.webm", size: 5, content_type: "video/webm"}

      kept = Repo.insert!(%{row | message_id: first.id})
      Repo.insert!(%{row | message_id: second.id, expires_at: DateTime.truncate(DateTime.utc_now(), :second)})

      assert {:ok, 1} = ClipExpiry.run_once(dir: dir, now: tomorrow())
      assert File.exists?(Path.join([dir, "a", "#{private}.webm"]))
      assert Repo.get(Attachment, kept.id)
    end
  end
end
