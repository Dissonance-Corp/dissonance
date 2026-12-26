defmodule DissonanceWeb.E2eeBackupControllerTest do
  @moduledoc """
  A person's backup of their encrypted conversations (docs/e2ee.md §15): the server keeps a
  wrapped key and sealed records it cannot read, per account, in the order they are written.

  The bytes are opaque to the server, so the tests send any bytes.
  """
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User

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

  defp signed_in(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    init_test_session(conn, %{token: token})
  end

  defp b64(bytes), do: Base.encode64(bytes)

  setup %{conn: conn} do
    on_exit(fn -> System.delete_env("E2EE_BACKUP_MAX_BYTES") end)
    ana = insert_user("Ana")

    %{
      ana: ana,
      pc: signed_in(conn, ana),
      laptop: signed_in(conn, ana),
      bruno: signed_in(conn, insert_user("Bruno"))
    }
  end

  defp start(conn, wrapped \\ "wrapped root") do
    conn
    |> put(~p"/api/e2ee/backup", %{version: 1, wrappedRoot: b64(wrapped)})
    |> json_response(200)
  end

  defp write(conn, records), do: post(conn, ~p"/api/e2ee/backup/records", %{records: records})

  defp records(conn, after_seq \\ 0, limit \\ 500),
    do:
      conn
      |> get(~p"/api/e2ee/backup/records?after=#{after_seq}&limit=#{limit}")
      |> json_response(200)

  test "an account starts with no backup, and turns one on", ctx do
    assert %{"data" => nil} = ctx.pc |> get(~p"/api/e2ee/backup") |> json_response(200)

    assert %{
             "data" => %{
               "version" => 1,
               "wrappedRoot" => wrapped,
               "records" => 0,
               "bytes" => 0,
               "maxBytes" => max
             }
           } = start(ctx.pc)

    assert Base.decode64!(wrapped) == "wrapped root"
    assert max == 100 * 1_048_576

    # Another device of the person sees it, to ask for the recovery key.
    assert %{"data" => %{"wrappedRoot" => ^wrapped}} =
             ctx.laptop |> get(~p"/api/e2ee/backup") |> json_response(200)

    # Someone else does not.
    assert %{"data" => nil} = ctx.bruno |> get(~p"/api/e2ee/backup") |> json_response(200)
  end

  test "records are kept as they came, read in the order written, and replaced or removed", ctx do
    start(ctx.pc)

    assert %{"written" => 3} =
             ctx.pc
             |> write([
               %{id: "m1", data: b64("one")},
               %{id: "m2", data: b64("two")},
               %{id: "verified:bruno", data: b64("v")}
             ])
             |> json_response(200)

    %{"records" => listed, "hasMore" => false} = records(ctx.laptop)

    assert Enum.map(listed, &{&1["id"], Base.decode64!(&1["data"])}) == [
             {"m1", "one"},
             {"m2", "two"},
             {"verified:bruno", "v"}
           ]

    [_, _, %{"seq" => last}] = listed

    # m1 edited (written again: it moves to the end), m2 deleted with its message.
    ctx.laptop
    |> write([%{id: "m1", data: b64("one, edited")}, %{id: "m2", data: nil}])
    |> json_response(200)

    assert Enum.map(records(ctx.pc)["records"], & &1["id"]) == ["verified:bruno", "m1"]
    # A device that had read everything reads only what changed after.
    assert [%{"id" => "m1", "data" => data}] = records(ctx.pc, last)["records"]
    assert Base.decode64!(data) == "one, edited"

    # In pages.
    %{"records" => [first], "hasMore" => true} = records(ctx.pc, 0, 1)
    assert %{"records" => [_], "hasMore" => false} = records(ctx.pc, first["seq"], 1)

    assert %{"data" => %{"records" => 2, "bytes" => 12}} =
             ctx.pc |> get(~p"/api/e2ee/backup") |> json_response(200)
  end

  test "a new recovery key re-wraps the root key and keeps the records", ctx do
    start(ctx.pc, "under the first key")
    write(ctx.pc, [%{id: "m1", data: b64("kept")}]) |> json_response(200)
    start(ctx.laptop, "under a new key")

    assert %{"data" => %{"wrappedRoot" => wrapped, "records" => 1}} =
             ctx.pc |> get(~p"/api/e2ee/backup") |> json_response(200)

    assert Base.decode64!(wrapped) == "under a new key"
  end

  test "turning it off deletes everything, and records are then refused", ctx do
    start(ctx.pc)
    write(ctx.pc, [%{id: "m1", data: b64("x")}]) |> json_response(200)
    assert ctx.laptop |> delete(~p"/api/e2ee/backup") |> response(204)
    assert %{"data" => nil} = ctx.pc |> get(~p"/api/e2ee/backup") |> json_response(200)

    assert %{"error" => "no_backup"} =
             ctx.pc |> write([%{id: "m1", data: b64("x")}]) |> json_response(409)

    assert %{"error" => "no_backup"} =
             ctx.pc |> get(~p"/api/e2ee/backup/records") |> json_response(409)

    # Turned on again: empty.
    start(ctx.pc)
    assert records(ctx.pc)["records"] == []
  end

  test "each account has its own", ctx do
    start(ctx.pc)
    start(ctx.bruno)
    write(ctx.pc, [%{id: "m1", data: b64("ana's")}]) |> json_response(200)
    write(ctx.bruno, [%{id: "m1", data: b64("bruno's")}]) |> json_response(200)
    assert [%{"data" => ana}] = records(ctx.pc)["records"]
    assert [%{"data" => bruno}] = records(ctx.bruno)["records"]
    assert {Base.decode64!(ana), Base.decode64!(bruno)} == {"ana's", "bruno's"}
  end

  test "an account keeps at most what the operator allows", ctx do
    System.put_env("E2EE_BACKUP_MAX_BYTES", "10")
    start(ctx.pc)
    write(ctx.pc, [%{id: "a", data: b64("123456")}]) |> json_response(200)

    assert %{"error" => "backup_full", "maxBytes" => 10} =
             ctx.pc |> write([%{id: "b", data: b64("12345")}]) |> json_response(413)

    # Replacing a record counts its new size, not both.
    write(ctx.pc, [%{id: "a", data: b64("1234567890")}]) |> json_response(200)
    # Removing makes room.
    write(ctx.pc, [%{id: "a", data: nil}, %{id: "b", data: b64("12345")}]) |> json_response(200)
    assert Enum.map(records(ctx.pc)["records"], & &1["id"]) == ["b"]
  end

  test "refuses what cannot be a backup, and writes nothing of a refused batch", ctx do
    assert ctx.pc
           |> put(~p"/api/e2ee/backup", %{version: 1, wrappedRoot: "not base64!"})
           |> json_response(422)

    assert ctx.pc
           |> put(~p"/api/e2ee/backup", %{version: 0, wrappedRoot: b64("x")})
           |> json_response(422)

    assert ctx.pc
           |> put(~p"/api/e2ee/backup", %{version: 1, wrappedRoot: b64(:binary.copy("x", 2000))})
           |> json_response(422)

    start(ctx.pc)

    refused = [
      [],
      for(n <- 1..101, do: %{id: "m#{n}", data: b64("x")}),
      [%{id: "", data: b64("x")}],
      [%{id: "with space", data: b64("x")}],
      [%{id: String.duplicate("x", 201), data: b64("x")}],
      [%{id: "m1", data: "not base64!"}],
      [%{id: "m1", data: b64("")}],
      [%{id: "m1", data: b64(:binary.copy("x", 64 * 1024 + 1))}],
      [%{id: "m1", data: b64("x")}, %{id: "m1", data: b64("y")}],
      [%{data: b64("x")}]
    ]

    for batch <- refused do
      assert %{"error" => "invalid"} = ctx.pc |> write(batch) |> json_response(422)
    end

    assert ctx.pc |> post(~p"/api/e2ee/backup/records", %{}) |> json_response(422)
    assert ctx.pc |> get(~p"/api/e2ee/backup/records?after=-1") |> json_response(422)
    assert records(ctx.pc)["records"] == []
  end

  test "is closed to who is not signed in", %{conn: conn} do
    assert conn |> get(~p"/api/e2ee/backup") |> json_response(401)
    assert conn |> post(~p"/api/e2ee/backup/records", %{records: []}) |> json_response(401)
  end
end
