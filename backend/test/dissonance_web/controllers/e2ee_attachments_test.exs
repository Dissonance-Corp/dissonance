defmodule DissonanceWeb.E2eeAttachmentsTest do
  @moduledoc """
  The files of an encrypted message (docs/e2ee.md §7): the app uploads opaque bytes and
  says, in the clear, which uploads the message holds; the server keeps them on the
  message, so they live and die with it.

  The bytes are opaque to the server, so the tests upload any bytes.
  """
  # Not async: flips SIGNED_ATTACHMENTS and writes into the real uploads folder.
  use DissonanceWeb.ConnCase, async: false

  import Ecto.Query

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{AttachmentLinks, DirectMessaging, E2ee, UploadSweeper}
  alias Dissonance.DirectMessaging.DirectMessage
  alias Dissonance.E2ee.Event

  @uploads Path.expand("priv/static/uploads")

  defp insert_user(name) do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "#{name}_#{n}@example.com",
      google_sub: "#{name}_#{n}",
      display_name: name
    })
    |> Repo.insert!()
  end

  # A signed-in app with a registered device.
  defp device(conn, user) do
    {:ok, {token, session}} = Accounts.create_session(user)
    {:ok, device} = E2ee.register_device(user, session.id, :crypto.strong_rand_bytes(32))
    {init_test_session(conn, %{token: token}), device.id}
  end

  setup %{conn: conn} do
    System.delete_env("SIGNED_ATTACHMENTS")
    on_exit(fn -> System.delete_env("SIGNED_ATTACHMENTS") end)

    # Files this test creates in the real folder, listed one per line in `made` and removed
    # afterwards (a file, not ETS: the test process is gone when on_exit runs).
    made = Path.join(System.tmp_dir!(), "made_#{System.unique_integer([:positive])}")
    File.write!(made, "")

    on_exit(fn ->
      made |> File.read!() |> String.split("\n", trim: true) |> Enum.each(&File.rm/1)
      File.rm(made)
    end)

    {ana, bruno} = {insert_user("Ana"), insert_user("Bruno")}
    :ok = Dissonance.DataCase.befriend(ana, bruno)
    {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
    {ana_pc, _} = device(conn, ana)
    {bruno_pc, bruno_pc_id} = device(conn, bruno)

    body = %{
      generation: 0,
      epoch: 1,
      groupInfo: Base.encode64("info"),
      welcome: Base.encode64("welcome"),
      devices: [bruno_pc_id]
    }

    ana_pc |> post(~p"/api/dm/#{conv.id}/e2ee", body) |> json_response(201)

    %{made: made, conv: conv, ana_pc: ana_pc, bruno_pc: bruno_pc}
  end

  defp track(made, path), do: File.write!(made, path <> "\n", [:append])

  defp disk(url),
    do: Path.join(@uploads, String.replace_prefix(AttachmentLinks.path_of(url), "/uploads/", ""))

  # A server-made public upload with `bytes`, in the real uploads folder.
  defp upload!(made, bytes \\ "sealed bytes", ext \\ ".bin") do
    name = Ecto.UUID.generate() <> ext
    File.mkdir_p!(@uploads)
    File.write!(Path.join(@uploads, name), bytes)
    track(made, Path.join(@uploads, name))
    "/uploads/" <> name
  end

  defp send_event(conn, conv, body), do: post(conn, ~p"/api/dm/#{conv.id}/e2ee/events", body)

  defp message_with(conn, conv, attachments, extra \\ %{}) do
    body =
      Map.merge(
        %{
          kind: "message",
          generation: 0,
          epoch: 1,
          data: Base.encode64("ciphertext"),
          attachments: attachments
        },
        extra
      )

    send_event(conn, conv, body)
  end

  defp history(conn, conv),
    do:
      conn |> get(~p"/api/dm/#{conv.id}/messages") |> json_response(200) |> Map.fetch!("messages")

  test "an app uploads opaque bytes like any file: the server stores them as they came", ctx do
    path = Path.join(System.tmp_dir!(), "sealed_#{System.unique_integer([:positive])}")
    sealed = :crypto.strong_rand_bytes(70_000)
    File.write!(path, sealed)
    on_exit(fn -> File.rm(path) end)

    upload = %Plug.Upload{
      path: path,
      filename: "file.bin",
      content_type: "application/octet-stream"
    }

    %{"attachment" => attachment} =
      ctx.ana_pc |> post(~p"/api/upload", %{file: upload}) |> json_response(200)

    track(ctx.made, disk(attachment["url"]))

    assert attachment["url"] =~ ~r|\A/uploads/[0-9a-f-]{36}\.bin\z|
    assert attachment["contentType"] == "application/octet-stream"
    assert attachment["size"] == 70_000
    # Not optimized, not re-encoded: byte for byte what the app sent.
    assert File.read!(disk(attachment["url"])) == sealed

    %{"message" => message} =
      ctx.ana_pc
      |> message_with(ctx.conv, [attachment["url"]])
      |> json_response(201)
      |> Map.fetch!("data")

    assert [%{"url" => url, "size" => 70_000}] = message["attachments"]
    assert url == attachment["url"]
  end

  test "a message holds its files: the server keeps them on it, in order, and knows nothing else about them",
       ctx do
    [first, second] = [upload!(ctx.made, "first sealed file"), upload!(ctx.made, "second")]

    item =
      ctx.ana_pc
      |> message_with(ctx.conv, [first, second])
      |> json_response(201)
      |> Map.fetch!("data")

    assert [
             %{
               "url" => ^first,
               "size" => 17,
               "contentType" => "application/octet-stream",
               "filename" => "encrypted.bin",
               "id" => id
             },
             %{"url" => ^second, "size" => 6}
           ] = item["message"]["attachments"]

    assert first =~ id
    assert item["message"]["encrypted"] == true

    # The other person gets them the same way: in the history and in the sequence.
    assert [%{"attachments" => [%{"url" => ^first}, %{"url" => ^second}]}] =
             history(ctx.bruno_pc, ctx.conv)

    assert [%{"message" => %{"attachments" => [%{"url" => ^first}, _]}}] =
             ctx.bruno_pc
             |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/events")
             |> json_response(200)
             |> Map.fetch!("events")

    # A message without files is as before.
    plain = ctx.ana_pc |> message_with(ctx.conv, []) |> json_response(201) |> Map.fetch!("data")
    assert plain["message"]["attachments"] == []
  end

  test "with signed attachments on, the files become private and go out with links that expire",
       ctx do
    System.put_env("SIGNED_ATTACHMENTS", "true")
    public = upload!(ctx.made, "sealed, soon private")

    item =
      ctx.ana_pc |> message_with(ctx.conv, [public]) |> json_response(201) |> Map.fetch!("data")

    assert [%{"url" => signed, "size" => 20}] = item["message"]["attachments"]
    assert signed =~ ~r|\A/uploads/a/[0-9a-f-]{36}\.bin\?e=\d+&s=|
    track(ctx.made, disk(signed))

    # What is stored is the private path; every reader gets a link of their own time.
    [stored] = Repo.get!(DirectMessage, item["messageId"]).attachments
    assert stored["url"] == AttachmentLinks.path_of(signed)
    assert [%{"attachments" => [%{"url" => again}]}] = history(ctx.bruno_pc, ctx.conv)
    assert AttachmentLinks.path_of(again) == stored["url"]

    # The same bytes under the private name; the public one, named by the id every reader
    # gets, goes once nothing else uses it.
    assert File.read!(disk(signed)) == "sealed, soon private"
    refute File.exists?(disk(public))
  end

  test "its files are kept while the message exists, and go with it", ctx do
    file = upload!(ctx.made)

    item =
      ctx.ana_pc |> message_with(ctx.conv, [file]) |> json_response(201) |> Map.fetch!("data")

    # The sweeper looks for references in the database; it runs here on a folder of its
    # own, with a copy of the file, old enough to be swept.
    dir = Path.join(System.tmp_dir!(), "sweep_#{System.unique_integer([:positive])}")
    File.mkdir_p!(dir)
    on_exit(fn -> File.rm_rf(dir) end)
    File.cp!(disk(file), Path.join(dir, Path.basename(file)))
    later = System.os_time(:second) + 30 * 86_400

    assert {:ok, %{orphans: 0}} = UploadSweeper.run_once(dir: dir, mode: :delete, now: later)
    assert File.exists?(Path.join(dir, Path.basename(file)))

    {:ok, _} = DirectMessaging.soft_delete_message(DirectMessaging.get_message(item["messageId"]))
    assert [%{"deleted" => true, "attachments" => []}] = history(ctx.bruno_pc, ctx.conv)

    assert {:ok, %{orphans: 1, deleted: 1}} =
             UploadSweeper.run_once(dir: dir, mode: :delete, now: later)

    refute File.exists?(Path.join(dir, Path.basename(file)))
  end

  test "only opaque uploads of this server are accepted, and only on a message", ctx do
    good = upload!(ctx.made)
    picture = upload!(ctx.made, "png bytes", ".png")
    empty = upload!(ctx.made, "")
    missing = "/uploads/#{Ecto.UUID.generate()}.bin"
    eleven = for _ <- 1..11, do: upload!(ctx.made)

    refused = [
      # Not a list, not paths.
      "#{good}",
      [%{url: good}],
      # A file that is not there, or has nothing in it.
      [missing],
      [empty],
      # Not opaque bytes, not a name the server made, not on this server, not public.
      [picture],
      ["/uploads/notes.bin"],
      ["https://example.com#{good}"],
      ["/uploads/a/#{Path.basename(good)}"],
      ["/uploads/../#{Path.basename(good)}"],
      # The same file twice, and more files than a message holds.
      [good, good],
      eleven
    ]

    for attachments <- refused do
      assert ctx.ana_pc |> message_with(ctx.conv, attachments) |> json_response(422) == %{
               "error" => "invalid"
             },
             inspect(attachments)
    end

    # An edit changes the text, and the rest is about the group: none of them holds files.
    %{"messageId" => message_id} =
      ctx.ana_pc |> message_with(ctx.conv, []) |> json_response(201) |> Map.fetch!("data")

    for extra <- [
          %{kind: "edit", messageId: message_id},
          %{kind: "proposal"},
          %{kind: "commit", groupInfo: Base.encode64("info")}
        ] do
      assert ctx.ana_pc |> message_with(ctx.conv, [good], extra) |> json_response(422) == %{
               "error" => "invalid"
             },
             inspect(extra)
    end

    # Nothing of what was refused got into the conversation.
    assert Repo.aggregate(from(e in Event, where: e.conversation_id == ^ctx.conv.id), :count) == 1
    assert [%{"attachments" => []}] = history(ctx.bruno_pc, ctx.conv)

    # Ten is fine.
    ten = Enum.take(eleven, 10)
    item = ctx.ana_pc |> message_with(ctx.conv, ten) |> json_response(201) |> Map.fetch!("data")
    assert Enum.map(item["message"]["attachments"], & &1["url"]) == ten
  end
end
