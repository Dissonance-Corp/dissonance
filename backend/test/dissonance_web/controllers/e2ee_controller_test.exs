defmodule DissonanceWeb.E2eeControllerTest do
  use DissonanceWeb.ConnCase, async: true

  import Ecto.Query

  alias Dissonance.Accounts
  alias Dissonance.Accounts.{Session, User}
  alias Dissonance.{DirectMessaging, E2ee}

  defp insert_user do
    n = System.unique_integer([:positive])

    %User{}
    |> User.changeset(%{
      email: "user_#{n}@example.com",
      google_sub: "sub_#{n}",
      display_name: "User #{n}"
    })
    |> Repo.insert!()
  end

  # A signed-in app: its own session, so its own device.
  defp sign_in(conn, user) do
    {:ok, {token, session}} = Accounts.create_session(user)
    {init_test_session(conn, %{token: token}), token, session}
  end

  defp key(n \\ nil), do: :crypto.hash(:sha256, "key #{n || System.unique_integer()}")
  defp b64(bytes), do: Base.encode64(bytes)

  # Signs in and registers a device. Returns the conn and the device's id.
  defp device(conn, user, signature_key \\ key()) do
    {conn, _token, _session} = sign_in(conn, user)

    id =
      conn
      |> post(~p"/api/e2ee/device", %{signatureKey: b64(signature_key)})
      |> json_response(201)
      |> get_in(["data", "device"])

    {conn, id}
  end

  defp conversation(a, b) do
    :ok = Dissonance.DataCase.befriend(a, b)
    {:ok, conv} = DirectMessaging.open_conversation(a.id, b.id)
    conv
  end

  defp publish(conn, packages, last_resort \\ nil) do
    body = %{keyPackages: Enum.map(packages, &b64/1)}
    body = if last_resort, do: Map.put(body, :lastResort, b64(last_resort)), else: body
    conn |> post(~p"/api/e2ee/key-packages", body) |> json_response(200) |> Map.fetch!("data")
  end

  describe "a device" do
    test "is registered once per session, with its public signing key", %{conn: conn} do
      user = insert_user()
      {conn, _token, _session} = sign_in(conn, user)
      signature_key = key()

      assert conn |> get(~p"/api/e2ee/device") |> json_response(404) == %{"error" => "no_device"}

      created =
        conn
        |> post(~p"/api/e2ee/device", %{signatureKey: b64(signature_key)})
        |> json_response(201)

      assert %{"user" => user_id, "device" => device_id, "signatureKey" => returned} =
               created["data"]

      assert user_id == user.id
      assert returned == b64(signature_key)

      assert created["data"]["keyPackages"] == %{
               "count" => 0,
               "lastResort" => false,
               "max" => 100
             }

      # An app that retries gets the same device.
      again =
        conn
        |> post(~p"/api/e2ee/device", %{signatureKey: b64(signature_key)})
        |> json_response(201)

      assert again["data"]["device"] == device_id

      assert conn |> get(~p"/api/e2ee/device") |> json_response(200) |> get_in(["data", "device"]) ==
               device_id

      # A device keeps its key: another one for the same session is refused.
      assert conn |> post(~p"/api/e2ee/device", %{signatureKey: b64(key())}) |> json_response(409) ==
               %{"error" => "device_exists"}

      assert [%{id: ^device_id}] = E2ee.list_devices([user.id])
    end

    test "can come with the id its app chose, and goes on under a new session", %{conn: conn} do
      user = insert_user()
      {first, _token, session} = sign_in(conn, user)
      {id, signature_key} = {Ecto.UUID.generate(), key()}
      register = fn conn, body -> post(conn, ~p"/api/e2ee/device", body) end

      created =
        first |> register.(%{id: id, signatureKey: b64(signature_key)}) |> json_response(201)

      assert created["data"]["device"] == id
      # The same request again, and without the id: the same device.
      assert first
             |> register.(%{id: id, signatureKey: b64(signature_key)})
             |> json_response(201)
             |> get_in(["data", "device"]) == id

      assert first
             |> register.(%{signatureKey: b64(signature_key)})
             |> json_response(201)
             |> get_in(["data", "device"]) == id

      # This session's device cannot change its id.
      assert first
             |> register.(%{id: Ecto.UUID.generate(), signatureKey: b64(signature_key)})
             |> json_response(409)

      # Another app cannot take an id that is in use, whoever it belongs to.
      {second, _, _} = sign_in(conn, user)

      assert second
             |> register.(%{id: id, signatureKey: b64(signature_key)})
             |> json_response(409) == %{"error" => "device_exists"}

      {stranger, _, _} = sign_in(conn, insert_user())
      assert stranger |> register.(%{id: id, signatureKey: b64(key())}) |> json_response(409)

      for bad <- ["not-a-uuid", "", 7] do
        assert second |> register.(%{id: bad, signatureKey: b64(key())}) |> json_response(422) ==
                 %{"error" => "invalid_device_id"}
      end

      # The session ends (revoked, expired). The app signs in again and is the same device.
      Repo.delete_all(from s in Session, where: s.id == ^session.id)
      assert E2ee.list_devices([user.id]) == []
      {again, _, _} = sign_in(conn, user)

      assert again
             |> register.(%{id: id, signatureKey: b64(signature_key)})
             |> json_response(201)
             |> get_in(["data", "device"]) == id

      assert [%{id: ^id}] = E2ee.list_devices([user.id])
    end

    test "needs a 32-byte key in base64", %{conn: conn} do
      {conn, _, _} = sign_in(conn, insert_user())

      for bad <- [nil, "", "not base64!", b64("short"), b64(:crypto.strong_rand_bytes(33)), 42] do
        assert conn |> post(~p"/api/e2ee/device", %{signatureKey: bad}) |> json_response(422) ==
                 %{"error" => "invalid_signature_key"}
      end
    end

    test "is one per signed-in app, and each has its own", %{conn: conn} do
      user = insert_user()
      {_pc, pc} = device(conn, user)
      {_phone, phone} = device(conn, user)
      assert pc != phone

      assert E2ee.list_devices([user.id]) |> Enum.map(& &1.id) |> Enum.sort() ==
               Enum.sort([pc, phone])
    end

    test "ends with its session: signing out, revoking it, or letting it expire", %{conn: conn} do
      user = insert_user()
      {_conn, token, _session} = sign_in(conn, user)
      {:ok, _} = E2ee.register_device(user, Accounts.session_id(token), key())
      {_conn, other_token, other_session} = sign_in(conn, user)
      {:ok, other} = E2ee.register_device(user, other_session.id, key())
      {:ok, _} = E2ee.put_key_packages(other, ["a package"])
      assert length(E2ee.list_devices([user.id])) == 2

      # Revoked from Settings › Sessions: the device and its key packages go with it.
      :ok = Accounts.delete_user_session(user, other_session.id, token)
      assert [_only] = E2ee.list_devices([user.id])
      assert Repo.aggregate(E2ee.KeyPackage, :count) == 0
      assert Accounts.session_id(other_token) == nil

      # A session past its time no longer counts, even before it is purged.
      past = DateTime.utc_now() |> DateTime.add(-60, :second) |> DateTime.truncate(:second)
      Repo.update_all(from(s in Session, where: s.user_id == ^user.id), set: [expires_at: past])
      assert E2ee.list_devices([user.id]) == []
      assert Accounts.session_id(token) == nil

      Accounts.purge_expired_sessions()
      assert Repo.aggregate(E2ee.Device, :count) == 0
    end

    test "can be removed by its own app", %{conn: conn} do
      user = insert_user()
      {conn, _id} = device(conn, user)
      publish(conn, ["one"], "last")

      assert conn |> delete(~p"/api/e2ee/device") |> response(204)
      assert E2ee.list_devices([user.id]) == []
      assert Repo.aggregate(E2ee.KeyPackage, :count) == 0
      # Removing what is not there is not an error.
      assert conn |> delete(~p"/api/e2ee/device") |> response(204)
    end

    test "is not there for someone who is not signed in", %{conn: conn} do
      assert conn |> get(~p"/api/e2ee/device") |> json_response(401)
      assert conn |> post(~p"/api/e2ee/device", %{signatureKey: b64(key())}) |> json_response(401)
    end
  end

  describe "key packages" do
    test "are published in batches, with one last-resort package that is replaced", %{conn: conn} do
      {conn, _id} = device(conn, insert_user())

      assert publish(conn, ["p1", "p2", "p3"]) == %{
               "count" => 3,
               "lastResort" => false,
               "max" => 100
             }

      assert publish(conn, ["p4"], "resort 1") == %{
               "count" => 4,
               "lastResort" => true,
               "max" => 100
             }

      # Only the last-resort one: the others stay, and there is still one last resort.
      assert publish(conn, [], "resort 2") == %{"count" => 4, "lastResort" => true, "max" => 100}
      assert Repo.aggregate(from(k in E2ee.KeyPackage, where: k.last_resort), :count) == 1

      assert Repo.one(from k in E2ee.KeyPackage, where: k.last_resort, select: k.data) ==
               "resort 2"

      assert conn |> get(~p"/api/e2ee/key-packages") |> json_response(200) ==
               %{"data" => %{"count" => 4, "lastResort" => true, "max" => 100}}
    end

    test "are refused when malformed, too large or too many, and then nothing is stored", %{
      conn: conn
    } do
      {conn, _id} = device(conn, insert_user())

      refused = fn body ->
        conn |> post(~p"/api/e2ee/key-packages", body) |> json_response(422)
      end

      assert refused.(%{keyPackages: ["not base64!"]})["error"] == "invalid_key_package"
      assert refused.(%{keyPackages: [b64("ok"), b64("")]})["error"] == "invalid_key_package"

      assert refused.(%{keyPackages: [b64(:crypto.strong_rand_bytes(4097))]})["error"] ==
               "invalid_key_package"

      assert refused.(%{keyPackages: "p1"})["error"] == "invalid_key_package"
      assert refused.(%{keyPackages: [], lastResort: 7})["error"] == "invalid_key_package"

      publish(conn, Enum.map(1..99, &"p#{&1}"))

      assert refused.(%{keyPackages: [b64("p100"), b64("p101")]}) == %{
               "error" => "too_many_key_packages",
               "max" => 100
             }

      assert publish(conn, ["p100"])["count"] == 100
    end

    test "need a registered device", %{conn: conn} do
      {conn, _, _} = sign_in(conn, insert_user())

      assert conn
             |> post(~p"/api/e2ee/key-packages", %{keyPackages: [b64("p")]})
             |> json_response(404)

      assert conn |> get(~p"/api/e2ee/key-packages") |> json_response(404)
    end
  end

  describe "in a conversation" do
    setup %{conn: conn} do
      {ana, bruno} = {insert_user(), insert_user()}
      conv = conversation(ana, bruno)
      {ana_conn, ana_pc} = device(conn, ana, key("ana pc"))
      {bruno_pc_conn, bruno_pc} = device(conn, bruno, key("bruno pc"))
      {bruno_phone_conn, bruno_phone} = device(conn, bruno, key("bruno phone"))

      %{
        ana: ana,
        bruno: bruno,
        conv: conv,
        ana_conn: ana_conn,
        ana_pc: ana_pc,
        bruno_pc_conn: bruno_pc_conn,
        bruno_pc: bruno_pc,
        bruno_phone_conn: bruno_phone_conn,
        bruno_phone: bruno_phone
      }
    end

    test "a member sees the devices of everyone in it, with their keys", ctx do
      listed =
        ctx.ana_conn
        |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/devices")
        |> json_response(200)
        |> Map.fetch!("data")

      assert Enum.sort_by(listed, & &1["device"]) ==
               Enum.sort_by(
                 [
                   %{
                     "user" => ctx.ana.id,
                     "device" => ctx.ana_pc,
                     "signatureKey" => b64(key("ana pc")),
                     "accountSignature" => nil,
                     "accountKey" => nil
                   },
                   %{
                     "user" => ctx.bruno.id,
                     "device" => ctx.bruno_pc,
                     "signatureKey" => b64(key("bruno pc")),
                     "accountSignature" => nil,
                     "accountKey" => nil
                   },
                   %{
                     "user" => ctx.bruno.id,
                     "device" => ctx.bruno_phone,
                     "signatureKey" => b64(key("bruno phone")),
                     "accountSignature" => nil,
                     "accountKey" => nil
                   }
                 ],
                 & &1["device"]
               )
    end

    test "someone outside it sees nothing and takes nothing", %{conn: conn} = ctx do
      publish(ctx.bruno_pc_conn, ["bruno pc 1"])
      {stranger, _id} = device(conn, insert_user())

      assert stranger |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/devices") |> json_response(403)

      assert stranger
             |> post(~p"/api/dm/#{ctx.conv.id}/e2ee/key-packages", %{devices: [ctx.bruno_pc]})
             |> json_response(403)

      assert stranger |> get(~p"/api/dm/not-an-id/e2ee/devices") |> json_response(403)
      assert publish(ctx.bruno_pc_conn, [])["count"] == 1
    end

    test "a member takes one key package per device, and each one-time package once", ctx do
      publish(ctx.bruno_pc_conn, ["bruno pc 1", "bruno pc 2"])
      publish(ctx.bruno_phone_conn, ["bruno phone 1"], "bruno phone resort")

      claim = fn devices ->
        ctx.ana_conn
        |> post(~p"/api/dm/#{ctx.conv.id}/e2ee/key-packages", %{devices: devices})
        |> json_response(200)
      end

      first = claim.([ctx.bruno_pc, ctx.bruno_phone])
      assert first["missing"] == []
      by_device = Map.new(first["data"], &{&1["device"], &1})
      assert map_size(by_device) == 2

      assert by_device[ctx.bruno_phone] == %{
               "user" => ctx.bruno.id,
               "device" => ctx.bruno_phone,
               "signatureKey" => b64(key("bruno phone")),
               "accountSignature" => nil,
               "accountKey" => nil,
               "keyPackage" => b64("bruno phone 1"),
               "lastResort" => false
             }

      # Either of the PC's two packages (published together, so in no particular order).
      first_of_pc = by_device[ctx.bruno_pc]["keyPackage"]
      assert first_of_pc in [b64("bruno pc 1"), b64("bruno pc 2")]
      assert by_device[ctx.bruno_pc]["lastResort"] == false

      # The next request gets the PC's other package, and the phone's last resort.
      second = claim.([ctx.bruno_pc, ctx.bruno_phone])
      by_device = Map.new(second["data"], &{&1["device"], {&1["keyPackage"], &1["lastResort"]}})
      assert {second_of_pc, false} = by_device[ctx.bruno_pc]
      assert Enum.sort([first_of_pc, second_of_pc]) == [b64("bruno pc 1"), b64("bruno pc 2")]
      assert by_device[ctx.bruno_phone] == {b64("bruno phone resort"), true}

      # The PC ran out and has no last resort; the phone's last resort is still there.
      third = claim.([ctx.bruno_pc, ctx.bruno_phone])
      assert third["missing"] == [ctx.bruno_pc]
      assert [%{"device" => phone, "lastResort" => true}] = third["data"]
      assert phone == ctx.bruno_phone

      assert publish(ctx.bruno_pc_conn, [])["count"] == 0

      assert publish(ctx.bruno_phone_conn, []) == %{
               "count" => 0,
               "lastResort" => true,
               "max" => 100
             }
    end

    test "a device that is not of this conversation is not handed out", %{conn: conn} = ctx do
      {outsider_conn, outsider} = device(conn, insert_user())
      publish(outsider_conn, ["outsider 1"])

      answer =
        ctx.ana_conn
        |> post(~p"/api/dm/#{ctx.conv.id}/e2ee/key-packages", %{
          devices: [outsider, Ecto.UUID.generate(), "junk"]
        })
        |> json_response(200)

      assert answer["data"] == []
      assert length(answer["missing"]) == 3
      assert publish(outsider_conn, [])["count"] == 1

      assert ctx.ana_conn
             |> post(~p"/api/dm/#{ctx.conv.id}/e2ee/key-packages", %{devices: "all"})
             |> json_response(422)
    end

    test "a device whose session ended is no longer listed nor handed out", ctx do
      publish(ctx.bruno_phone_conn, ["bruno phone 1"])

      [phone_session] =
        Repo.all(from d in E2ee.Device, where: d.id == ^ctx.bruno_phone, select: d.session_id)

      Repo.delete_all(from s in Session, where: s.id == ^phone_session)

      listed =
        ctx.ana_conn
        |> get(~p"/api/dm/#{ctx.conv.id}/e2ee/devices")
        |> json_response(200)
        |> Map.fetch!("data")

      assert Enum.map(listed, & &1["device"]) |> Enum.sort() ==
               Enum.sort([ctx.ana_pc, ctx.bruno_pc])

      answer =
        ctx.ana_conn
        |> post(~p"/api/dm/#{ctx.conv.id}/e2ee/key-packages", %{devices: [ctx.bruno_phone]})
        |> json_response(200)

      assert answer == %{"data" => [], "missing" => [ctx.bruno_phone]}
    end
  end

  test "two requests at once never get the same one-time package" do
    user = insert_user()
    {:ok, {_token, session}} = Accounts.create_session(user)
    {:ok, device} = E2ee.register_device(user, session.id, key())
    {:ok, _} = E2ee.put_key_packages(device, Enum.map(1..20, &"package #{&1}"))

    taken =
      1..20
      |> Task.async_stream(fn _ -> E2ee.claim_key_packages([device]) end, max_concurrency: 10)
      |> Enum.flat_map(fn {:ok, claimed} ->
        Enum.map(claimed, fn {_device, data, _} -> data end)
      end)

    assert length(taken) == 20
    assert length(Enum.uniq(taken)) == 20
    assert E2ee.count_key_packages(device) == 0
  end
end
