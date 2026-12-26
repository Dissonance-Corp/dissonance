defmodule Dissonance.UploadSweeperTest do
  use Dissonance.DataCase, async: false

  alias Dissonance.{DirectMessaging, Messaging, UploadSweeper}
  alias Dissonance.Accounts.User
  alias Dissonance.Channels.Channel
  alias Dissonance.Servers.Server

  @day 86_400

  setup do
    dir = Path.join(System.tmp_dir!(), "sweep_#{System.unique_integer([:positive])}")
    File.mkdir_p!(dir)
    on_exit(fn -> File.rm_rf!(dir) end)
    %{dir: dir}
  end

  defp user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{email: "sw_#{n}@example.com", google_sub: "sw_sub_#{n}", display_name: "Ana"})
    |> Repo.insert!()
  end

  defp channel(owner) do
    server = %Server{} |> Server.changeset(%{name: "Sweep Test", owner_id: owner.id}) |> Repo.insert!()
    %Channel{} |> Channel.changeset(%{name: "general", type: "text", server_id: server.id}) |> Repo.insert!()
  end

  # A server-named file in `dir`, last changed `days_ago` days ago. Returns its name.
  defp file!(dir, days_ago, ext \\ "png") do
    name = "#{Ecto.UUID.generate()}.#{ext}"
    path = Path.join(dir, name)
    File.write!(path, "x")
    File.touch!(path, System.os_time(:second) - days_ago * @day)
    name
  end

  defp attachment(name),
    do: %{"url" => "/uploads/#{name}", "filename" => "f.png", "size" => 1, "contentType" => "image/png"}

  test "deletes old files nothing refers to, and only those", %{dir: dir} do
    u = user()
    ch = channel(u)

    in_message = file!(dir, 30)
    {:ok, _} = Messaging.create_message(%{content: "", channel_id: ch.id, author_id: u.id, attachments: [attachment(in_message)]})

    # Referred to from any column, in any form (here: a full address in an avatar).
    avatar = file!(dir, 30)
    u |> Ecto.Changeset.change(avatar_url: "https://chat.example.com/uploads/#{avatar}") |> Repo.update!()

    orphan = file!(dir, 30)
    just_uploaded = file!(dir, 1)
    File.write!(Path.join(dir, "notes.txt"), "not a server-made name")
    File.mkdir_p!(Path.join(dir, "desktop/native/1.0.0"))
    File.write!(Path.join(dir, "desktop/native/1.0.0/app.exe"), "build")

    assert {:ok, %{orphans: 1, deleted: 1, bytes: 1}} = UploadSweeper.run_once(dir: dir, mode: :delete)

    refute File.exists?(Path.join(dir, orphan))
    for kept <- [in_message, avatar, just_uploaded, "notes.txt", "desktop/native/1.0.0/app.exe"],
        do: assert(File.exists?(Path.join(dir, kept)), kept)
  end

  test "report mode (the default) deletes nothing", %{dir: dir} do
    orphan = file!(dir, 30)
    assert {:ok, %{orphans: 1, deleted: 0}} = UploadSweeper.run_once(dir: dir, mode: :report)
    assert File.exists?(Path.join(dir, orphan))
    assert :off = UploadSweeper.run_once(dir: dir, mode: :off)
  end

  test "UPLOAD_SWEEP picks the mode" do
    on_exit(fn -> System.delete_env("UPLOAD_SWEEP") end)
    System.delete_env("UPLOAD_SWEEP")
    assert UploadSweeper.mode() == :report
    System.put_env("UPLOAD_SWEEP", " Delete ")
    assert UploadSweeper.mode() == :delete
    System.put_env("UPLOAD_SWEEP", "off")
    assert UploadSweeper.mode() == :off
    System.put_env("UPLOAD_SWEEP", "yes please")
    assert UploadSweeper.mode() == :report
  end

  test "a deleted channel message lets go of its files", %{dir: dir} do
    u = user()
    ch = channel(u)
    name = file!(dir, 30)
    {:ok, msg} = Messaging.create_message(%{content: "look", channel_id: ch.id, author_id: u.id, attachments: [attachment(name)]})

    assert {:ok, %{orphans: 0}} = UploadSweeper.run_once(dir: dir, mode: :report)

    {:ok, deleted} = Messaging.soft_delete_message(msg)
    assert deleted.deleted
    assert Repo.preload(Repo.reload!(deleted), :attachments, force: true).attachments == []

    assert {:ok, %{orphans: 1, deleted: 1}} = UploadSweeper.run_once(dir: dir, mode: :delete)
    refute File.exists?(Path.join(dir, name))
  end

  test "a deleted direct message lets go of its files", %{dir: dir} do
    a = user()
    b = user()
    :ok = Dissonance.DataCase.befriend(a, b)
    {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
    name = file!(dir, 30)

    {:ok, msg} =
      DirectMessaging.create_message(conv.id, a, %{
        attachments: [Map.put(attachment(name), "id", Ecto.UUID.generate())]
      })

    assert {:ok, %{orphans: 0}} = UploadSweeper.run_once(dir: dir, mode: :report)

    {:ok, deleted} = DirectMessaging.soft_delete_message(msg)
    assert Repo.reload!(deleted).attachments == []

    assert {:ok, %{orphans: 1, deleted: 1}} = UploadSweeper.run_once(dir: dir, mode: :delete)
  end

  describe "referenced/1" do
    test "says which of the given files the database mentions" do
      u = user()
      ch = channel(u)
      id = Ecto.UUID.generate()
      private = "a/#{Ecto.UUID.generate()}.webm"
      free = "#{Ecto.UUID.generate()}.png"

      # In a message's text, in an avatar, and one nothing mentions.
      {:ok, _} = Messaging.create_message(%{content: "see /uploads/#{private}", channel_id: ch.id, author_id: u.id})
      Repo.update_all(from(x in User, where: x.id == ^u.id), set: [avatar_url: "https://chat.example/uploads/#{id}.webp"])

      assert UploadSweeper.referenced([private, "#{id}.webp", free]) == MapSet.new([private, "#{id}.webp"])
      assert UploadSweeper.referenced([free]) == MapSet.new()
      assert UploadSweeper.referenced([]) == MapSet.new()
    end

    test "a name that only starts like a mentioned one is not it" do
      u = user()
      id = Ecto.UUID.generate()
      Repo.update_all(from(x in User, where: x.id == ^u.id), set: [avatar_url: "/uploads/#{id}.webm"])

      assert UploadSweeper.referenced(["#{id}.web", "a/#{id}.webm"]) == MapSet.new()
    end

    test "a name it cannot look for counts as in use" do
      odd = ["../secret.png", "desktop/app.exe", "100%.png"]
      assert UploadSweeper.referenced(odd) == MapSet.new(odd)
    end
  end
end
