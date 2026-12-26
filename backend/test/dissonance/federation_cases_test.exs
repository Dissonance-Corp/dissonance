defmodule Dissonance.FederationCasesTest do
  @moduledoc """
  The federation protocol's cases (`design/federation`, docs/federation-protocol.md): this
  implementation makes exactly the headers they give, accepts what they accept, and refuses
  the rest for the reason they say. A second implementation, in Node, checks the same files
  (`design/federation/check.mjs`).
  """
  use ExUnit.Case, async: false

  alias Dissonance.Federation
  alias Dissonance.Federation.{DeviceLists, GroupAdds, Guests, Keys, Signature}

  @dir Path.expand("../design/federation", File.cwd!())

  defp read(name), do: @dir |> Path.join(name) |> File.read!() |> Jason.decode!()

  # A key from its seed, checked against its public key and id.
  defp key(k) do
    {public, private} =
      :crypto.generate_key(:eddsa, :ed25519, Base.decode16!(k["seed"], case: :lower))

    assert Base.url_encode64(public, padding: false) == k["publicKey"]
    assert Keys.key_id(public) == k["keyId"]
    Map.merge(k, %{"public" => public, "private" => private})
  end

  defp keys(cases), do: Map.new(cases["keys"], &{&1["name"], key(&1)})

  test "signed requests: exactly these headers, accepted" do
    cases = read("signature.json")
    keys = keys(cases)

    for r <- cases["requests"] do
      k = keys[r["key"]]
      signer = {k["keyId"], &:crypto.sign(:eddsa, :none, &1, [k["private"], :ed25519])}

      headers =
        Signature.sign(
          r["method"],
          r["url"],
          r["body"],
          k["domain"],
          signer,
          r["created"],
          r["nonce"]
        )

      assert Map.new(headers) == %{
               "content-digest" => r["contentDigest"],
               "signature-input" => r["signatureInput"],
               "signature" => r["signature"]
             },
             r["name"]

      "sig1=" <> params = r["signatureInput"]

      assert Signature.base(r["method"], r["url"], r["contentDigest"], params) ==
               r["signatureBase"]

      {:ok, parsed} = Signature.parse(Map.new(headers))
      assert {parsed.domain, parsed.key_id} == {k["domain"], k["keyId"]}

      assert :ok =
               Signature.verify(
                 parsed,
                 r["method"],
                 r["url"],
                 r["body"],
                 k["public"],
                 r["created"]
               )
    end
  end

  test "signed requests: the refused ones, for their reason" do
    cases = read("signature.json")
    keys = keys(cases) |> Map.values()

    for r <- cases["refused"] do
      headers = %{
        "content-digest" => r["contentDigest"],
        "signature-input" => r["signatureInput"],
        "signature" => r["signature"]
      }

      reason =
        case Signature.parse(headers) do
          {:error, reason} ->
            reason

          {:ok, parsed} ->
            k = Enum.find(keys, &(&1["domain"] == parsed.domain and &1["keyId"] == parsed.key_id))

            {:error, reason} =
              Signature.verify(parsed, r["method"], r["url"], r["body"], k["public"], r["now"])

            reason
        end

      assert Atom.to_string(reason) == r["reason"], r["name"]
    end
  end

  test "a key handing over to the next one" do
    cases = read("signature.json")
    keys = keys(cases)
    rotation = cases["rotation"]
    message = Keys.rotation_message(rotation["domain"], keys[rotation["newKey"]]["public"])

    assert Base.encode16(message, case: :lower) == rotation["message"]

    assert Keys.valid?(
             message,
             Base.url_decode64!(rotation["signature"], padding: false),
             keys[rotation["oldKey"]]["public"]
           )
  end

  test "a device list signed by the person's home; the refused ones for their reason" do
    cases = read("device-list.json")
    key = read("signature.json") |> keys() |> Map.fetch!(cases["key"])

    key_id = key["keyId"]

    known = fn
      ^key_id -> {:ok, key["public"]}
      _ -> {:error, :unknown_key}
    end

    check = fn signed, now ->
      DeviceLists.verify(signed, cases["domain"], cases["user"], now: now, key: known)
    end

    list = cases["list"]

    assert {:ok, %{"devices" => devices, "accountKey" => account_key}} =
             check.(cases["signed"], cases["now"])

    assert {devices, account_key} == {list["devices"], list["accountKey"]}

    # This implementation signs exactly these bytes.
    signer = {key["keyId"], &:crypto.sign(:eddsa, :none, &1, [key["private"], :ed25519])}

    assert DeviceLists.sign(list["user"], list["devices"], list["accountKey"],
             domain: list["domain"],
             signer: signer,
             now: list["at"]
           ) == cases["signed"]

    for r <- cases["refused"] do
      assert {:error, reason} = check.(r["signed"], r["now"])
      assert Atom.to_string(reason) == r["reason"], r["name"]
    end
  end

  test "who added whom to a group, signed by the adder's home; the refused ones for their reason" do
    cases = read("group-add.json")
    key = read("signature.json") |> keys() |> Map.fetch!(cases["key"])

    key_id = key["keyId"]

    known = fn
      ^key_id -> {:ok, key["public"]}
      _ -> {:error, :unknown_key}
    end

    check = fn signed, now ->
      GroupAdds.verify(signed, cases["domain"], cases["by"], cases["conversation"],
        now: now,
        key: known
      )
    end

    add = cases["add"]
    assert {:ok, users, _at} = check.(cases["signed"], cases["now"])
    assert users == Enum.map(add["users"], &{&1["domain"], &1["id"]})
    # Only who they are goes in it, sorted.
    assert Enum.all?(add["users"], &(Map.keys(&1) == ["domain", "id"]))
    assert users == Enum.sort(users)

    # This implementation signs exactly these bytes.
    signer = {key["keyId"], &:crypto.sign(:eddsa, :none, &1, [key["private"], :ed25519])}

    assert GroupAdds.sign(add["conversation"], add["by"], Enum.reverse(add["users"]),
             domain: add["domain"],
             signer: signer,
             now: add["at"]
           ) == cases["signed"]

    for r <- cases["refused"] do
      assert {:error, reason} = check.(r["signed"], r["now"])
      assert Atom.to_string(reason) == r["reason"], r["name"]
    end
  end

  describe "an identity token" do
    setup do
      before = Application.get_env(:dissonance, Federation)
      # The instance the token is for.
      Application.put_env(:dissonance, Federation, mode: :allowlist, domain: "b.example")
      on_exit(fn -> Application.put_env(:dissonance, Federation, before) end)
      :ok
    end

    test "verifies with the home's key and is accepted; the refused ones for their reason" do
      cases = read("identity-token.json")
      key = read("signature.json") |> keys() |> Map.fetch!(cases["key"])
      [h, c, s] = String.split(cases["token"], ".")

      assert Jason.decode!(Base.url_decode64!(h, padding: false)) == cases["header"]
      assert Jason.decode!(Base.url_decode64!(c, padding: false)) == cases["claims"]
      assert Keys.valid?(h <> "." <> c, Base.url_decode64!(s, padding: false), key["public"])
      assert :ok = Guests.check_claims(cases["claims"], cases["now"])

      for r <- cases["refused"] do
        assert {:error, reason} =
                 Guests.check_claims(Map.merge(cases["claims"], r["changes"]), cases["now"])

        assert Atom.to_string(reason) == r["reason"], r["name"]
      end
    end
  end
end
