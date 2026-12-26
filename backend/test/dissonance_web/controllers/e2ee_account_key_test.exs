defmodule DissonanceWeb.E2eeAccountKeyTest do
  @moduledoc """
  The account key (docs/e2ee.md §15): its public half kept with the backup, each device's
  signature by it, checked before it is stored, and both in a conversation's device list.

  The apps derive the key from the backup's root key; here any Ed25519 key does.
  """
  use DissonanceWeb.ConnCase, async: false

  alias Dissonance.Accounts
  alias Dissonance.Accounts.User
  alias Dissonance.{DirectMessaging, E2ee}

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

  defp b64(bytes), do: Base.encode64(bytes)

  # A signed-in app with its registered device: {conn, device id, its signing key}.
  defp device(conn, user) do
    {:ok, {token, _session}} = Accounts.create_session(user)
    conn = init_test_session(conn, %{token: token})
    key = :crypto.strong_rand_bytes(32)

    id =
      conn
      |> post(~p"/api/e2ee/device", %{signatureKey: b64(key)})
      |> json_response(201)
      |> get_in(["data", "device"])

    {conn, id, key}
  end

  defp account_key, do: :crypto.generate_key(:eddsa, :ed25519)

  defp sign({_public, private}, user, device, signing_key),
    do:
      :crypto.sign(:eddsa, :none, E2ee.statement(user.id, device, signing_key), [
        private,
        :ed25519
      ])

  defp start_backup(conn, {public, _private} \\ account_key()) do
    conn
    |> put(~p"/api/e2ee/backup", %{
      version: 1,
      wrappedRoot: b64("wrapped"),
      accountKey: b64(public)
    })
    |> json_response(200)
  end

  defp sign_devices(conn, signatures) do
    post(conn, ~p"/api/e2ee/device-signatures", %{
      signatures:
        Enum.map(signatures, fn {device, signature} ->
          %{device: device, signature: b64(signature)}
        end)
    })
  end

  defp listed(conn, conv) do
    conn |> get(~p"/api/dm/#{conv.id}/e2ee/devices") |> json_response(200) |> Map.fetch!("data")
  end

  setup %{conn: conn} do
    {ana, bruno} = {insert_user("Ana"), insert_user("Bruno")}
    :ok = Dissonance.DataCase.befriend(ana, bruno)
    {:ok, conv} = DirectMessaging.open_conversation(ana.id, bruno.id)
    {pc, pc_id, pc_key} = device(conn, ana)
    {laptop, laptop_id, laptop_key} = device(conn, ana)
    {bruno_conn, bruno_id, _} = device(conn, bruno)

    %{
      ana: ana,
      bruno: bruno,
      conv: conv,
      pc: pc,
      pc_id: pc_id,
      pc_key: pc_key,
      laptop: laptop,
      laptop_id: laptop_id,
      laptop_key: laptop_key,
      bruno_conn: bruno_conn,
      bruno_id: bruno_id
    }
  end

  test "the server checks a signature as the apps make it (the shared cases)" do
    # design/e2ee/account.json, devices[0]: made by dissonance_e2ee::account.
    public = Base.decode64!("E94FhE/7BUKzzyrMD/M2Hu6mLm8/XU2E9JOJyM85pfg=")
    signing = Base.decode64!("BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=")

    signature =
      Base.decode64!(
        "GpsJnOT4USlq4pWwyPB5+k4MLNLhalKuiK/oZJlBrIxeSAnL0AU7ABLpzJNQPIWGvjyEhlw/nHEURhnMmhv7Bw=="
      )

    device = %E2ee.Device{
      user_id: "4ac6b925-ff59-4d84-8cc3-f82ab8bbf3d5",
      id: "6f1e2d3c-0001-4a5b-8c7d-9e0f1a2b3c4d",
      signature_key: signing
    }

    assert E2ee.valid_signature?(public, device, signature)

    refute E2ee.valid_signature?(
             public,
             %{device | id: "6f1e2d3c-0001-4a5b-8c7d-9e0f1a2b3c4e"},
             signature
           )

    refute E2ee.valid_signature?(public, device, :binary.part(signature, 0, 63))
  end

  test "the account key is kept with the backup, and a new recovery key keeps it", ctx do
    {public, _} = keys = account_key()
    assert %{"data" => %{"accountKey" => key}} = start_backup(ctx.pc, keys)
    assert Base.decode64!(key) == public

    # A new recovery key: the same root key, the same account key (the app may leave it out).
    assert %{"data" => %{"accountKey" => ^key}} =
             ctx.laptop
             |> put(~p"/api/e2ee/backup", %{version: 1, wrappedRoot: b64("under a new key")})
             |> json_response(200)

    assert ctx.pc
           |> put(~p"/api/e2ee/backup", %{
             version: 1,
             wrappedRoot: b64("x"),
             accountKey: b64("short")
           })
           |> json_response(422)
  end

  test "devices are signed by the account key, and the others see it", ctx do
    keys = account_key()
    start_backup(ctx.pc, keys)

    # The device that turned the backup on signs itself and the person's other device.
    assert %{"signed" => 2} =
             ctx.pc
             |> sign_devices([
               {ctx.pc_id, sign(keys, ctx.ana, ctx.pc_id, ctx.pc_key)},
               {ctx.laptop_id, sign(keys, ctx.ana, ctx.laptop_id, ctx.laptop_key)}
             ])
             |> json_response(200)

    {public, _} = keys
    devices = listed(ctx.bruno_conn, ctx.conv)
    anas = Enum.filter(devices, &(&1["user"] == ctx.ana.id))
    assert length(anas) == 2

    for d <- anas do
      assert d["accountKey"] == b64(public)
      signing = if d["device"] == ctx.pc_id, do: ctx.pc_key, else: ctx.laptop_key
      assert d["accountSignature"] == b64(sign(keys, ctx.ana, d["device"], signing))
    end

    # Bruno has no account key: nothing of it in his entry.
    assert [%{"accountKey" => nil, "accountSignature" => nil}] =
             Enum.filter(devices, &(&1["user"] == ctx.bruno.id))
  end

  test "a signature that does not hold, or of someone else's device, stores nothing", ctx do
    keys = account_key()
    start_backup(ctx.pc, keys)
    good = {ctx.pc_id, sign(keys, ctx.ana, ctx.pc_id, ctx.pc_key)}

    refused = [
      # Made by another key.
      [good, {ctx.laptop_id, sign(account_key(), ctx.ana, ctx.laptop_id, ctx.laptop_key)}],
      # Of the laptop, sent for the pc.
      [{ctx.pc_id, sign(keys, ctx.ana, ctx.laptop_id, ctx.laptop_key)}],
      # Bruno's device, even with a signature that holds for it.
      [{ctx.bruno_id, sign(keys, ctx.bruno, ctx.bruno_id, :crypto.strong_rand_bytes(32))}],
      [],
      [good, good]
    ]

    for batch <- refused do
      assert %{"error" => "invalid"} = ctx.pc |> sign_devices(batch) |> json_response(422)
    end

    assert ctx.pc
           |> post(~p"/api/e2ee/device-signatures", %{
             signatures: [%{device: "x", signature: "!"}]
           })
           |> json_response(422)

    assert Enum.all?(listed(ctx.pc, ctx.conv), &is_nil(&1["accountSignature"]))
  end

  test "without an account key there is nothing to sign with", ctx do
    assert %{"error" => "no_account_key"} =
             ctx.pc
             |> sign_devices([{ctx.pc_id, :crypto.strong_rand_bytes(64)}])
             |> json_response(409)

    # A backup from before the account key has none either.
    ctx.pc
    |> put(~p"/api/e2ee/backup", %{version: 1, wrappedRoot: b64("old")})
    |> json_response(200)

    assert %{"error" => "no_account_key"} =
             ctx.pc
             |> sign_devices([{ctx.pc_id, :crypto.strong_rand_bytes(64)}])
             |> json_response(409)
  end

  test "turning the backup off, or a new account key, voids the signatures", ctx do
    keys = account_key()
    start_backup(ctx.pc, keys)

    ctx.pc
    |> sign_devices([{ctx.pc_id, sign(keys, ctx.ana, ctx.pc_id, ctx.pc_key)}])
    |> json_response(200)

    # A new backup elsewhere (a new root key, so a new account key).
    other = account_key()
    start_backup(ctx.laptop, other)

    assert [%{"accountSignature" => nil}] =
             Enum.filter(listed(ctx.pc, ctx.conv), &(&1["device"] == ctx.pc_id))

    ctx.pc
    |> sign_devices([{ctx.pc_id, sign(other, ctx.ana, ctx.pc_id, ctx.pc_key)}])
    |> json_response(200)

    assert ctx.pc |> delete(~p"/api/e2ee/backup") |> response(204)

    assert Enum.all?(
             listed(ctx.pc, ctx.conv),
             &(is_nil(&1["accountSignature"]) and is_nil(&1["accountKey"]))
           )
  end

  test "is closed to who is not signed in", %{conn: conn} do
    assert conn |> post(~p"/api/e2ee/device-signatures", %{signatures: []}) |> json_response(401)
  end
end
