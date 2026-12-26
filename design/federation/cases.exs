# Writes the federation protocol's cases (docs/federation-protocol.md) from fixed keys:
#
#     cd backend && mix run ../design/federation/cases.exs
#
# It writes design/federation/signature.json, identity-token.json, device-list.json and
# group-add.json.
# Ed25519 signatures are deterministic, so running it again gives the same files; the
# backend checks itself against them (test/dissonance/federation_cases_test.exs) and so does
# a second implementation in Node (design/federation/check.mjs).

alias Dissonance.Federation.{DeviceLists, GroupAdds, Keys, Signature}

dir = Path.expand("../design/federation", File.cwd!())
b64u = &Base.url_encode64(&1, padding: false)

key = fn name, domain ->
  seed = :crypto.hash(:sha256, "dissonance-federation case key " <> name)
  {public, private} = :crypto.generate_key(:eddsa, :ed25519, seed)
  %{name: name, domain: domain, seed: seed, public: public, private: private, id: Keys.key_id(public)}
end

sign_with = fn k -> fn data -> :crypto.sign(:eddsa, :none, data, [k.private, :ed25519]) end end

a = key.("a", "a.example")
a2 = key.("a2", "a.example")
b = key.("b", "b.example")

key_view = fn k ->
  %{
    name: k.name,
    domain: k.domain,
    seed: Base.encode16(k.seed, case: :lower),
    publicKey: b64u.(k.public),
    keyId: k.id
  }
end

created = 1_795_000_000

request = fn name, k, method, url, body, nonce ->
  headers = Signature.sign(method, url, body, k.domain, {k.id, sign_with.(k)}, created, nonce)
  h = Map.new(headers)
  "sig1=" <> params = h["signature-input"]

  %{
    name: name,
    key: k.name,
    method: method,
    url: url,
    body: body,
    created: created,
    nonce: nonce,
    contentDigest: h["content-digest"],
    signatureInput: h["signature-input"],
    signatureBase: Signature.base(method, url, h["content-digest"], params),
    signature: h["signature"]
  }
end

inbox = ~s({"id":"7d3c1a5e-2f4b-4c6d-8e9f-0a1b2c3d4e5f","kind":"ping","body":{},"at":"2026-11-18T12:00:00Z"})
post = request.("POST with a JSON body", a, "POST", "https://b.example/api/federation/v1/inbox", inbox, "Kq3vN8sWx2LmPz7RtYb4Hc")

get =
  request.(
    "GET without a body (the digest of an empty body)",
    a,
    "GET",
    "https://b.example/api/federation/v1/dm/0e1f2a3b-4c5d-4e6f-8a9b-c0d1e2f3a4b5/events?after=12",
    nil,
    "Qw9eRt5yUi3oPa1sDf7gHj"
  )

refused = fn name, base, changes, reason ->
  Map.merge(
    %{name: name, from: base.name, method: base.method, url: base.url, body: base.body, now: created},
    changes
  )
  |> Map.merge(%{
    signatureInput: changes[:signatureInput] || base.signatureInput,
    signature: changes[:signature] || base.signature,
    contentDigest: changes[:contentDigest] || base.contentDigest,
    reason: reason
  })
end

other_signature =
  sign_with.(b).(post.signatureBase) |> then(&("sig1=:" <> Base.encode64(&1) <> ":"))

refusals = [
  refused.("the body changed", post, %{body: String.replace(inbox, "ping", "pong")}, "digest_mismatch"),
  refused.("another address", post, %{url: "https://c.example/api/federation/v1/inbox"}, "bad_signature"),
  refused.("another method", post, %{method: "PUT"}, "bad_signature"),
  refused.("older than five minutes", post, %{now: created + 301}, "expired"),
  refused.("more than a minute ahead", post, %{now: created - 61}, "from_the_future"),
  refused.(
    "another label",
    post,
    %{signatureInput: String.replace_prefix(post.signatureInput, "sig1=", "sig2=")},
    "bad_signature_input"
  ),
  refused.(
    "other covered components",
    post,
    %{signatureInput: String.replace(post.signatureInput, ~s("content-digest"), ~s("content-digest" "@authority"))},
    "bad_signature_input"
  ),
  refused.(
    "another algorithm",
    post,
    %{signatureInput: String.replace(post.signatureInput, ~s(alg="ed25519"), ~s(alg="rsa-pss-sha512"))},
    "bad_signature_input"
  ),
  refused.("signed by another key than its keyid", post, %{signature: other_signature}, "bad_signature")
]

rotation_message = Keys.rotation_message(a.domain, a2.public)

signature = %{
  description:
    "Signed requests between instances (docs/federation-protocol.md section 4): RFC 9421 with Ed25519 over @method, @target-uri and content-digest (RFC 9530, SHA-256). Keys come from their 32-byte seed. A request must give exactly these headers; each refused one must be refused with that reason (checked at `now`).",
  keys: [key_view.(a), key_view.(a2), key_view.(b)],
  requests: [post, get],
  refused: refusals,
  rotation: %{
    description:
      "A new key (a2) signed by the one it replaces (a): the card lists it with signedBy {key: <old key id>, signature}.",
    domain: a.domain,
    oldKey: a.name,
    newKey: a2.name,
    message: Base.encode16(rotation_message, case: :lower),
    signature: b64u.(sign_with.(a).(rotation_message))
  }
}

header = %{"alg" => "EdDSA", "typ" => "JWT", "kid" => a.id}

claims = %{
  "iss" => a.domain,
  "aud" => b.domain,
  "sub" => "3b9f0c2d-6e7a-4f81-9b2c-5d4e3f2a1b0c",
  "use" => "guest",
  "jti" => "Lp0oKi9jUh8yGt7fRd6eSw",
  "iat" => created,
  "exp" => created + 120,
  "username" => "ana",
  "displayName" => "Ana",
  "avatar" => nil
}

signed = b64u.(Jason.encode!(header)) <> "." <> b64u.(Jason.encode!(claims))
token = signed <> "." <> b64u.(sign_with.(a).(signed))

identity_token = %{
  description:
    "An identity token (docs/federation-protocol.md section 6): a JWT signed with EdDSA by the person's home (a.example) for the instance they go to (b.example). b.example accepts it at `now` once; the refused ones are the same claims with one change, and must be refused for that reason.",
  key: a.name,
  header: header,
  claims: claims,
  token: token,
  now: created + 10,
  refused: [
    %{name: "for another instance", changes: %{"aud" => "c.example"}, reason: "wrong_audience"},
    %{name: "expired", changes: %{"exp" => created + 5}, reason: "expired"},
    %{name: "not for a guest session", changes: %{"use" => "login"}, reason: "invalid"},
    %{name: "valid for more than five minutes", changes: %{"exp" => created + 301}, reason: "invalid"}
  ]
}

person = "3b9f0c2d-6e7a-4f81-9b2c-5d4e3f2a1b0c"

devices = [
  %{
    "device" => "9c8b7a6f-5e4d-4c3b-8a29-1f0e0d0c0b0a",
    "signatureKey" => Base.encode64(:crypto.hash(:sha256, "case device 1")),
    "accountSignature" => Base.encode64(:crypto.hash(:sha512, "case device 1 signature"))
  },
  %{
    "device" => "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d",
    "signatureKey" => Base.encode64(:crypto.hash(:sha256, "case device 2")),
    "accountSignature" => nil
  }
]

account_key = Base.encode64(:crypto.hash(:sha256, "case account key"))

list_by = fn k, user ->
  DeviceLists.sign(user, devices, account_key, domain: a.domain, signer: {a.id, sign_with.(k)}, now: created)
end

signed_list = list_by.(a, person)
list_bytes = Base.url_decode64!(signed_list["list"], padding: false)

device_list = %{
  description:
    "A device list signed by the person's home (docs/federation-protocol.md section 8.4): a.example signs the list of one of its people's devices. Another instance accepts it at `now`, checking it against a.example's key; the refused ones must be refused for that reason.",
  key: a.name,
  domain: a.domain,
  user: person,
  signed: signed_list,
  list: Jason.decode!(list_bytes),
  message: Base.encode16("dissonance-federation devices v1" <> <<0>> <> list_bytes, case: :lower),
  now: created + 3600,
  refused: [
    %{
      name: "about another person",
      signed: list_by.(a, "0f0e0d0c-0b0a-4908-8706-050403020100"),
      now: created + 10,
      reason: "invalid"
    },
    %{name: "signed by another key than its key id", signed: list_by.(b, person), now: created + 10, reason: "bad_signature"},
    %{name: "older than a day", signed: signed_list, now: created + 86_400 + 1, reason: "stale"},
    %{name: "more than a minute ahead", signed: signed_list, now: created - 61, reason: "stale"}
  ]
}

group = "5e4d3c2b-1a09-4f8e-9d7c-6b5a49382716"

added = [
  %{"domain" => "b.example", "id" => "c1d2e3f4-a5b6-4c7d-8e9f-0a1b2c3d4e5f", "username" => "bruno"},
  %{"domain" => "a.example", "id" => "0f0e0d0c-0b0a-4908-8706-050403020100", "username" => "ana"}
]

add_by = fn k, by, conversation ->
  GroupAdds.sign(conversation, by, added, domain: a.domain, signer: {a.id, sign_with.(k)}, now: created)
end

signed_add = add_by.(a, person, group)
add_bytes = Base.url_decode64!(signed_add["add"], padding: false)

group_add = %{
  description:
    "Who added whom to a group, signed by the adder's home (docs/federation-protocol.md section 8.7): a.example signs that one of its people adds two people to a group hosted elsewhere. The hub passes it on unchanged, and the instance of someone added accepts it at `now`, checking it against a.example's key; the refused ones must be refused for that reason.",
  key: a.name,
  domain: a.domain,
  by: person,
  conversation: group,
  signed: signed_add,
  add: Jason.decode!(add_bytes),
  message: Base.encode16("dissonance-federation group add v1" <> <<0>> <> add_bytes, case: :lower),
  now: created + 3600,
  refused: [
    %{
      name: "by another person",
      signed: add_by.(a, "0f0e0d0c-0b0a-4908-8706-050403020100", group),
      now: created + 10,
      reason: "invalid"
    },
    %{
      name: "about another group",
      signed: add_by.(a, person, "00000000-0000-4000-8000-000000000001"),
      now: created + 10,
      reason: "invalid"
    },
    %{name: "signed by another key than its key id", signed: add_by.(b, person, group), now: created + 10, reason: "bad_signature"},
    %{name: "older than seven days and an hour", signed: signed_add, now: created + 7 * 86_400 + 3600 + 1, reason: "stale"},
    %{name: "more than a minute ahead", signed: signed_add, now: created - 61, reason: "stale"}
  ]
}

File.mkdir_p!(dir)
File.write!(Path.join(dir, "signature.json"), Jason.encode!(signature, pretty: true) <> "\n")
File.write!(Path.join(dir, "identity-token.json"), Jason.encode!(identity_token, pretty: true) <> "\n")
File.write!(Path.join(dir, "device-list.json"), Jason.encode!(device_list, pretty: true) <> "\n")
File.write!(Path.join(dir, "group-add.json"), Jason.encode!(group_add, pretty: true) <> "\n")
IO.puts("wrote #{dir}")
