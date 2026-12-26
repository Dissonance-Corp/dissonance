# Federation protocol: specification (version 1)

**English** · [Português (Brasil)](pt-BR/federation-protocol.md)

This is what an instance must do to federate with Dissonance instances: the
requests between instances, their bodies and answers, and what each side
checks. [federation.md](federation.md) is the design (why it works this way,
what was considered); this page is the contract. Where they differ, this page
says what runs.

**Status: experimental.** Federation is off by default (`FEDERATION=off`)
until an independent review (federation.md, section 15, step 10). Version 1
can still change before that review.

"Must" and "must not" are requirements; "should" is a strong recommendation.
The cases in `design/federation/` (section 14) are part of the
specification: an implementation that disagrees with them is wrong.

## 1. Conventions

- **Transport.** HTTPS only, to `https://<domain>` (port 443, or the port in
  the domain). Bodies are JSON in UTF-8 (`Content-Type: application/json`),
  except the file downloads of section 8.6. Field names are camelCase.
- **Errors** are `{"error": "<code>"}` with the status the section gives. A
  receiver must not echo what it received in an error.
- **Bytes** in bodies (ciphertext, group info, welcomes, key packages,
  device keys) are standard base64 with padding. Keys on the card, key
  signatures and tokens are base64url without padding.
- **Ids** of accounts, conversations, messages, devices and uploads are
  lowercase UUIDs. An account is always named by its id **at its home
  instance**.
- **Times** in bodies are ISO 8601 in UTC; in signatures and tokens, Unix
  seconds.
- **Domains** are normalized: lowercase, no scheme, no path, no trailing dot;
  a port only when it is not 443 (8443 is the only other one production
  accepts). An instance's domain must never change once it federates.
- **A person** is described as
  `{"id", "username", "displayName", "avatar"}`: their id and username at
  home (`[a-z0-9_.]{3,32}`, without `@domain`), a display name (at most 100
  characters) and `avatar`, an `https` address on the home's own `/uploads/`
  or `null`. Where a body can name people of several instances it adds
  `"domain"` (a **reference**, "ref" below).

## 2. The instance card

`GET https://<domain>/api/federation/instance`, unsigned, public. 404 while
federation is off.

```json
{
  "protocol": "dissonance-federation",
  "versions": [1],
  "domain": "a.example",
  "name": "Casa da Ana",
  "web": "https://www.a.example",
  "keys": [
    {"id": "Pq5Od1P8tqCA", "publicKey": "<32 bytes, base64url>", "createdAt": "…",
     "retiredAt": null, "signedBy": {"key": "<previous key id>", "signature": "…"}}
  ],
  "accepts": {"guests": true, "friends": true, "dm": ["direct", "group"]},
  "software": {"name": "dissonance", "version": "…", "source": "https://…"}
}
```

- `domain` must equal the domain it was fetched from.
- `web`: the origin of the instance's web app. Other instances let pages of
  that origin call them with a guest session's token, never with cookies
  (federation.md, section 7.4).
- `keys`: the current key and the ones retired in the last 7 days.
- `accepts`: what the instance takes from others. Informative: every request
  is still checked.

## 3. Keys

- Ed25519. A key's **id** is the first 12 characters of the base64url of the
  SHA-256 of its 32-byte public key. Its **fingerprint**, for people to
  compare, is the SHA-256 in lowercase hex, in groups of four.
- **First contact.** An instance learns a peer's keys by reading its card over
  HTTPS, or checks them against a fingerprint its team pasted when adding the
  peer. With a fingerprint, only that key and the keys it signed (see
  rotation, below) are remembered; other keys on the same card are not.
- **Rotation.** A new key is signed by the one it replaces, over:

  ```
  "dissonance-federation key v1" || 0x00 || uint16_be(len(domain)) || domain || new_public_key
  ```

  and listed with `signedBy`. The old key stays on the card, retired, for 7
  days. A receiver accepts a new key only when a key it remembers signed it.
- **A key that changes any other way** pauses the peer (`key_changed`): no
  request from it is accepted until the receiving team trusts the new key. It
  is a reinstall or an attack, and a person decides which.
- A receiver that meets an unknown key id reads the card again, at most every
  10 seconds per peer, and at most 30 times a minute for requests from one IP
  address.

## 4. Signed requests

Every request under `/api/federation/v1/` is signed with HTTP Message
Signatures ([RFC 9421](https://www.rfc-editor.org/rfc/rfc9421)), exactly as
follows:

```
Content-Digest: sha-256=:<base64 SHA-256 of the body>:
Signature-Input: sig1=("@method" "@target-uri" "content-digest");created=<unix seconds>;nonce="<16–64 visible ASCII>";keyid="<domain>#<key id>";alg="ed25519"
Signature: sig1=:<base64 Ed25519 signature>:
```

- A request without a body signs the digest of an empty body.
- `@target-uri` is `https://<receiver's domain><path>[?<query>]`. The receiver
  rebuilds it from **its own domain**, never from the `Host` header.
- The signature base (RFC 9421, section 2.5) is four lines joined by `\n`,
  with no newline at the end:

  ```
  "@method": POST
  "@target-uri": https://b.example/api/federation/v1/inbox
  "content-digest": sha-256=:…:
  "@signature-params": ("@method" "@target-uri" "content-digest");created=…;nonce="…";keyid="a.example#…";alg="ed25519"
  ```

- The label is `sig1`; one signature only; exactly these three components and
  these four parameters, in this order. Anything else is refused, not guessed.

The receiver checks, in this order, and answers the first failure:

| Check | Refusal |
| --- | --- |
| The headers parse as above | 401 `missing_signature` / `bad_signature_input` / `bad_signature` |
| `keyid`'s domain is normalized and not the receiver's own | 401 `bad_key_id` / 403 `self` |
| The receiver talks to that domain (mode, not paused or blocked) | 403 `not_allowed` |
| The key id is a key of that domain the receiver remembers, or learns now from its card (section 3), within the limit per IP address | 401 `unknown_key`; 429 `rate_limited` |
| `Content-Digest` is the digest of the body received | 401 `digest_mismatch` |
| `created` is at most 60 s ahead and at most 300 s old | 401 `from_the_future` / `expired` |
| The signature verifies | 401 `bad_signature` |
| The nonce was never seen from that domain (kept at least 5 minutes) | 401 `replayed` |
| Within the peer's limit (600 requests a minute) | 429 `rate_limited`, `Retry-After` |

- The peer's limit is counted only for a request whose signature holds:
  nobody else can use it up in the peer's name.
- Why a key couldn't be had (the card unreachable, a private address, a
  changed key…) is never told to the caller: the answer is `unknown_key`.
  The receiver keeps the reason for its team.

Answers are not signed: TLS protects them. Who sent a request is the domain
of its `keyid`, written `domain` below.

## 5. The inbox

What must arrive is queued by the sender and delivered to
`POST /api/federation/v1/inbox`:

```json
{"id": "<unique id, 1–64 characters>", "kind": "<kind>", "body": {…}, "at": "<when it was queued>"}
```

- **200** `{"ok": true, "duplicate": false}`: done. A receiver remembers item
  ids for 8 days; the same id again answers `duplicate: true` and changes
  nothing.
- **422** `{"error": …}` (`unknown_kind`, `invalid`, `not_found`, …): refused
  for what it is. The sender must not send it again.
- **Sender rules.** For each peer, items go one at a time, in the order they
  were queued: an item waits until the one before it to the same peer is
  delivered. After a network error, 5xx, 401, 403, 404, 408, 425 or 429, it
  waits 10 s, then 20, 40… up to an hour, and tries again; after 7 days it
  gives up and marks the peer unreachable.

| Kind | Body | Section |
| --- | --- | --- |
| `ping` | `{}` | (an admin's test) |
| `guest.revoke` | `{"account"}` | 6 |
| `friend.request`, `friend.accept`, `friend.remove` | see section 7 | 7 |
| `dm.state`, `dm.event`, `dm.welcome` | see section 8.2 | 8.2 |
| `dm.message` | `{"conversation", "message", "action"}` | 8.5 |
| `dm.group` | see section 8.7 | 8.7 |

Typing, status, call states, notifications and the requests of sections 6–11
are **not** queued: they are sent once.

## 6. Guests

A person joins a server on another instance with the account they have
(federation.md, section 7).

**At home.** Their app asks `POST /api/federation/identity-token`
`{"audience": "<domain, or the host of its web app>"}` (their own session) and
gets `{"token", "expiresAt", "domain", "web"}`. The token is a JWT:

- header `{"alg": "EdDSA", "typ": "JWT", "kid": "<home key id>"}`;
- claims `iss` (home domain), `aud` (the visited domain), `sub` (account id),
  `use: "guest"`, `jti` (16–64 characters, single use), `iat`, `exp` (the
  home issues 120 s; a receiver refuses more than 300 s), `username`,
  `displayName`, `avatar`;
- signed with the home's instance key, over `base64url(header) "." base64url(claims)`.

The home remembers which instances it gave tokens for: its people's list of
connected instances (`GET /api/federation/connections`) and where to send
`guest.revoke`. A person gets at most 30 tokens a minute.

**At the visited instance.** The app sends `POST /api/federation/guest-session`
`{"token"}`, unsigned (limited per IP address). The instance checks: it takes
guests; it talks to `iss`; `use`, `aud`, `exp`/`iat` (60 s of clock skew), the
claims' formats; the signature with the key `kid` names; `jti` never used.
Then it finds or makes the person's guest account (username
`<username>@<iss>`) and answers
`{"token", "expiresAt", "user": {"id", "username", "displayName", "avatarUrl", "homeDomain"}, "homeWeb"}`.
The session lasts 24 hours, is used only as `Authorization: Bearer` (never a
cookie), and renews through home the same way. It holds only while the
visited instance takes guests from `iss`: blocking, pausing or removing that
peer, its key changing without a signature, or federation being turned off
ends it, and it is checked again on every request.

Refusals: 404 `not_accepting`; 403 `not_allowed` / `suspended` /
`key_changed`; 401 `invalid` / `wrong_audience` / `expired` /
`from_the_future` / `bad_signature` / `replayed`; 429 `rate_limited`.

**`guest.revoke`** `{"account": "<id at home>"}`: the home ended that person's
sessions (suspended, access revoked, signed out everywhere); the visited
instance ends the guest's sessions. Without it a guest session still ends
within 24 hours.

A guest account may not, on the visited instance: create or own servers, make
friends, open direct messages (nor join their socket topics), or reach the
admin panel.

## 7. Friends

- `GET /api/federation/v1/users/:username`: the person (section 1) when
  someone of the receiver has that username, accepts friend requests from
  other instances and is not suspended; else 404.
- `friend.request` `{"from": person, "to": "<id at the receiver>"}`. If the
  receiver's person had already asked the sender's, the receiver accepts at
  once and answers with a `friend.accept`. At most 5 an hour from one
  instance to one person, counted before anything is stored.
- `friend.accept` `{"from": person, "to"}`: the receiver accepts only a
  request its own person (`to`) made to `from`, and never while either has
  blocked the other. `friend.remove` `{"from": {"id"}, "to"}`.
- A receiver keeps the other instance's person as a **card**: an account row
  with their home domain and id, username `<username>@<domain>`, no
  password.

## 8. Conversations across instances

One-to-one conversations and groups with people of several instances,
always end-to-end encrypted (federation.md, section 9; e2ee.md).

- **Hub and followers.** The instance of the person who created the
  conversation is its **hub**. It numbers the conversation's sequence, keeps
  the group information and welcomes, and decides deletes, pins, membership
  and calls. Every other instance with someone in it is a **follower**: it
  keeps a copy with the same ids and numbers, its people's apps talk only to
  it, and it talks only to the hub. Two followers never talk.
- **Names in the group.** Inside a conversation people are named as the hub
  names them: the hub's own people by their id, everyone else as `id@domain`.
  A device's MLS credential is `user/device` or `user@domain/device`
  accordingly. Each device publishes a second set of key packages whose
  credential carries its own domain, for conversations hosted elsewhere.
- **Who may speak for whom.** In a request to the hub, `as` must be someone
  of the sending instance who is in the conversation. In a request to a
  follower, only its hub speaks. A peer with nobody in a conversation gets 404
  for it.
- **What a hub may name.** The people an item, a call or a group's line
  names must be in that conversation; a follower ignores anyone else (an
  item's message by someone who is not in it, nor sent an earlier item, is
  not kept).
- **Cards.** A receiver updates a person's card (names, picture) only from
  that person's own instance. A hub naming someone of a third instance may
  make their card, never change it; and a card made that way never takes a
  username their home's card would have (`<username>@<domain>`): the home's
  card does, and the other is renamed aside.

### 8.1 Opening

- One-to-one: `POST /api/federation/v1/dm`
  `{"conversation": "<new id>", "from": person, "to": "<id at the receiver>"}`.
  The receiver's person must be a friend of `from`. **201**
  `{"conversation"}`; **409** `{"error": "exists", "conversation"}` (they
  already have one); **403** `not_friends`; 404. The hub creates the
  conversation only after a 201.
- A group: the same route with
  `{"conversation", "kind": "group", "from": ref, "group": {"name", "owner": ref, "members": [ref…]}}`.
  The receiver keeps, of its own people, only those who are friends of
  `from`; with none, 403 `not_friends`. When `from` is of a third instance
  (neither the hub's nor the receiver's), the body also carries `signed`,
  and only the people it names are kept (section 8.7). The hub creates the
  group only when every instance with someone in it answered 201.

### 8.2 The sequence

- `dm.state` `{"conversation", "state"}`: encryption was turned on or reset.
  `state` is
  `{"protocol": "mls1", "generation", "group": "<conversation>:<generation>", "epoch", "seq", "since", "groupInfo"}`.
- `dm.event` `{"conversation", "event", "state"}`: an item the hub accepted.
  `event` is
  `{"seq", "generation", "kind", "epoch", "data", "sender": {"domain", "id"}, "senderDevice", "messageId", "message"}`.
  `kind` is `message`, `edit`, `proposal` or `commit`. `message` (for a
  `message` item) is
  `{"id", "replyToId", "insertedAt", "editedAt", "deleted", "pinned", "files": [{"size"}]}`,
  as the message is when the item is handed out.
- An item's `messageId`, or an `edit` item's message, must be one of that
  conversation's messages: an id another conversation already has is kept
  as the item without a message, and that other message is never touched.
- A follower keeps item *n* only after *n − 1*. On a gap it asks
  `GET /api/federation/v1/dm/:id/events?after=<seq>` →
  `{"events": […], "hasMore", "state"}` (pages of 200).
- `dm.welcome` `{"conversation", "generation", "seq", "device", "welcome"}`:
  one of the receiver's devices was added to the group; the receiver keeps
  the welcome for that device.

### 8.3 Sending from a follower

`POST /api/federation/v1/dm/:id/events` to the hub:

```json
{"as", "device", "kind", "generation", "epoch", "data",
 "replyToId", "messageId", "groupInfo", "welcome", "devices", "attachments"}
```

- `device` must be a device of `as` (the hub reads the person's device list
  again once if it doesn't know it). `attachments` are paths on the hub,
  from section 8.6.
- **201** `{"event", "state"}`: numbered. The follower keeps it like any
  `dm.event`.
- **409** `{"error": "wrong_epoch", "state"}`: not made in the current epoch;
  the app catches up and tries again. 409 `not_encrypted`.
- **403** `not_friends` / `not_author`; **422** `unknown_devices` /
  `invalid`; **429** `{"error": "rate_limited", "retry_after"}`; 404.
- Only the hub's people turn encryption on or reset a group.

### 8.4 Devices and key packages

- `GET /api/federation/v1/e2ee/devices?user=<id at home>&domain=<home>&conversation=<id>`
  → `{"devices": [{"device", "signatureKey", "accountSignature"}], "accountKey", "signed"}`.
  Without `domain`, or with the receiver's own, it is one of the receiver's
  people. The hub asks each person's home; a follower asks the hub for
  everyone who is not its own. A hub answers about a third instance's person
  from what it mirrored from their home, with their home's `signed`
  unchanged.
- **`signed`** is the list as the person's home signed it:
  `{"list": "<base64url bytes>", "key": "<key id>", "signature": "<base64url>"}`.
  The bytes are the JSON
  `{"v": 1, "domain", "user", "accountKey", "devices": [...], "at": <unix seconds>}`,
  devices sorted by id, and the signature, with the home's instance key, is
  over

  ```
  "dissonance-federation devices v1" || 0x00 || bytes
  ```

  An instance reading someone **through a hub** must take only what
  `signed` says: made by a key of that person's home (one it remembers, or
  read from the home's card over HTTPS), about that `domain` and `user`, `at`
  at most a day old and at most 60 s ahead. Without a valid `signed` it keeps
  what it had. Reading from the person's home itself, the answer is enough
  (TLS). A hub therefore cannot invent a device or an account key for
  someone of another instance; an instance can still lie about its own
  people, which the account key and safety numbers catch (e2ee.md, sections
  6 and 15).
- `POST /api/federation/v1/e2ee/key-packages`
  `{"conversation", "devices": [ids]}` →
  `{"keyPackages": [{"device", "keyPackage", "lastResort"}]}`. An instance
  gives its own devices' packages, from the set whose credential fits the
  conversation (section 8). A hub also gives a third instance's, asked of their
  home. At most 300 a minute per peer, and 10 a minute for one device: a
  device asked more often gives none for a while.

### 8.5 Deleting and pinning

- `POST /api/federation/v1/dm/:id/messages/:message_id`
  `{"as", "action": "delete" | "pin" | "unpin"}` to the hub → 200 `{"ok": true}`,
  403 `not_author` (only its author deletes a message), 404. The follower
  makes the change when the hub agrees.
- `dm.message` `{"conversation", "message", "action"}`: the hub did it; it
  goes to every follower but the one that asked. Deleting drops the message's
  ciphertext and files.

### 8.6 Files

Files are sealed by the apps (e2ee.md, section 7); no instance can read them.

- **To the hub.** Before passing on a message with files, the follower offers
  them: `POST /api/federation/v1/dm/:id/files`
  `{"as", "files": [{"id": "<upload id>", "size"}]}` (1 to 10, each at most
  the upload limit). The hub fetches each one,
  `GET /api/federation/v1/dm/:id/uploads/:upload_id` from the follower, which
  serves an upload only to the hub it offered it to, for 10 minutes. The hub
  keeps exactly the size offered, and answers **200** `{"paths": […]}`, its own
  paths in the same order. 403 `not_friends`, 422 `invalid`, 429, 502
  `unreachable`.
- **To the followers.** An item lists its message's files by size. A follower
  fetches them before keeping the item:
  `GET /api/federation/v1/dm/:id/messages/:message_id/files/:index` →
  the bytes (`application/octet-stream`), 404 for a deleted message.
  At most the size listed, within 5 minutes. A file it can't fetch holds the
  item, and the ones after it, until it can.
- At most 300 files an hour each way per peer: what a follower offers its
  hub, and what a hub makes a follower fetch.
- Each instance serves its copy to its own people with its own links.

### 8.7 Groups

- `dm.group` `{"conversation", "group": {"name", "owner": ref, "members": [ref…]}, "by": ref, "line"}`
  after any change: the whole group, the person who made the change, and the
  line it left (`{"id", "kind", "author": ref, "meta", "insertedAt"}`, `kind`
  one of `member_added`, `member_removed`, `member_left`, `renamed`). It also
  goes to the instance of someone who left, and `"members": []` tells an
  instance to drop its copy. A follower keeps a newly added person of its own
  only when they are friends of `by` (`from` in section 8.1), and `by` must be
  one of the group's members, of another instance than the follower: the
  follower's own people only change a group through it. The line's `author`
  must be in the group (or have just left it). People named in `meta.users`
  carry a `ref`.
- **Who added whom, when it wasn't one of the hub's people.** For one of its
  own people, the hub's `by` is all there is. For someone of a **third**
  instance it is not enough: a hub that knew of a friend of the follower's
  person, elsewhere, could name that friend and put the person in any group.
  So `dm.group` (and the group of section 8.1) then carries `signed`, made by
  the adder's home and passed on by the hub unchanged:
  `{"add": "<base64url bytes>", "key": "<key id>", "signature": "<base64url>"}`.
  The bytes are the JSON
  `{"v": 1, "domain", "by", "conversation", "users": [{"domain", "id"}…], "at": <unix seconds>}`
  (`domain` and `by`: the adder's home and their id there; `users` sorted by
  domain, then id), and the signature, with that home's instance key, is over

  ```
  "dissonance-federation group add v1" || 0x00 || bytes
  ```

  A follower keeps a newly added person of its own, added by someone of a
  third instance, only when `signed` is valid: made by a key of an instance
  it talks to, about that `domain`, `by` and `conversation`, `at` at most 7
  days and an hour old (as long as the hub keeps delivering the change) and
  at most 60 s ahead, and naming that person in `users`. Otherwise the person
  is left out, as if they were no friend of `by`.

  The hub passes `signed` on to every follower, so a follower that drops its
  copy (or a hub whose group ended) remembers, for those 7 days and an hour,
  the group's id, its hub and who left. In that time it refuses the group
  from any other instance (404 `not_found`), and a `signed` whose `at` is not
  later than when someone left doesn't bring them back: another follower
  can't host a group of that id there and put them back in, nor can the hub
  with an old statement.
- A follower's people change the group through it:
  `POST /api/federation/v1/dm/:id/group`
  `{"as", "action": "add", "users": [ref…]}` |
  `{"as", "action": "remove", "user": ref}` (themselves to leave) |
  `{"as", "action": "rename", "name"}` → **200** `{"group", "line"}`. The
  follower checks that people it adds are friends of `as`, and the hub checks
  it for its own people; the hub applies its usual rules (only the owner
  removes someone else). Adding, the follower sends `signed` too (above),
  about `as` and every person in `users`; the hub passes it on, and refuses
  to add someone of a third instance that it doesn't name (422 `unsigned`).
  From the answer, the follower takes of its own people only the ones `as`
  asked to add. 403 `not_owner` /
  `not_friends` / `not_a_member`, 404, 422 `too_many` / `nothing_to_add` /
  `remote` / `not_encrypted` / `unsigned` / `invalid`, 502 `unreachable`.
- Someone of another instance joins only an encrypted group.

### 8.8 Typing

`POST /api/federation/v1/dm/:id/typing` `{"person": ref, "typing": true | false}`
→ 204, 404. To the hub from a follower (its own people only); from the hub to
its followers (anyone but the follower's own people). A sender sends `true` at
most every 3 seconds per person and conversation, and `false` only after a
`true`. A receiver ends a `true` by itself 8 seconds after the last one.

### 8.9 Calls

One-to-one conversations only; the hub's LiveKit hosts the call.

- `POST /api/federation/v1/dm/:id/call`
  `{"as", "action": "start" | "accept" | "join" | "decline" | "leave", "video"}`
  → **200** `{"call", "version", "voice": {"token", "url", "room", "canSpeak", "canVideo", "serverMuted"}}`
  for `start`, `accept` and `join`; 204 for the others; 404 `no_call` /
  `not_found`; 403 `not_friends`; 422 `not_direct`. In the room the person
  goes by their id at home. `url` must be reachable from other instances.
- `call` is
  `{"conversationId", "state": "ringing" | "active" | "ended", "caller": ref, "callee": ref, "video", "startedAt", "answeredAt", "participants": [ref…], "reason"}`.
  A follower names only people in the conversation, and rings a phone at most
  30 times a minute for one hub and 6 a minute for one person.
- `POST /api/federation/v1/dm/:id/call-state` `{"call", "version", "line"}`
  from the hub, after every change: `version` is when it was sent
  (microseconds); a follower ignores one not newer than the last it kept.
  `line` is the call's line once it is over.
- `GET /api/federation/v1/dm/:id/call` → `{"call", "version"}` or 404
  `no_call`: a follower that keeps a call asks every 20 seconds, and a call
  the hub no longer has is over.
- The call is encrypted with a key from the conversation's group (e2ee.md,
  section 16): the hub's LiveKit sees who is in it, not what they say.

## 9. Status

`POST /api/federation/v1/presence`
`{"people": [{"id", "status": "online" | "away" | "dnd" | "offline", "game": {"name", "since"} | null}], "full"}`
→ 204.

- A sender tells only instances where the person has friends, and only while
  they show it there. Invisible is `offline`. `game` only for someone who
  shows their game activity.
- Changes go within seconds (`full: false`); every minute each of those
  instances gets the whole list (`full: true`).
- A receiver shows it only for cards that are friends of someone of its own;
  a whole list drops whoever it no longer has; an instance quiet for three
  minutes takes its people offline.

## 10. Notifications

`POST /api/federation/v1/notify`
`{"person": "<id at the receiver>", "kind": "mention", "server", "serverId", "channelId"}`
→ 204, 429 `rate_limited`, 422 `invalid`.

- The visited instance sends it when a message mentions a guest (by name, or
  @everyone/@here) who is not using the app there. Never the message's text.
- The home notifies the person only when they turned it on for that instance.
  It answers 204 either way. At most 120 a minute from one instance and 10 a
  minute for one person.

## 11. Reports

`POST /api/federation/v1/reports`
`{"report": "<id at the sender>", "person": "<id at the receiver>", "messageId", "reason", "messages": [copy…]}`
→ 201 `{"report"}`, 404 (not one of the receiver's people), 422, 429.

- A team passes a report about someone of another instance to that person's
  home. It must not include who made the report, nor files.
- Each message of the copy is
  `{"id", "authorId", "authorName", "content", "deleted", "editedAt", "insertedAt", "encrypted", "provided"}`
  (at most 50, `content` at most 4000 characters). `authorId` and
  `authorName` are set only for people of the receiver (never the reporter's,
  nor anyone else's); `provided: true` marks text the reporter's app gave for
  an encrypted message.
- The receiver keeps it as a report about its person, marked with the sending
  instance, without a reporter. The same `report` again is the same report.
  At most 20 an hour from one instance.

## 12. Limits

| What | Limit |
| --- | --- |
| Signed requests | 600 a minute per peer, counted once the signature holds |
| Requests whose key must be fetched first | 30 a minute per IP address |
| JSON bodies | 1 MB |
| An answer read by the guarded client | 1 MB, within 10 s (a file: its size, within 5 minutes) |
| Key packages | 300 a minute per peer, 10 a minute per device |
| Friend requests | 5 an hour from one instance to one person |
| Files of conversations | 300 an hour each way per peer |
| Calls ringing a phone | 30 a minute per peer, 6 a minute per person |
| Notifications | 120 a minute per peer, 10 a minute per person |
| Reports | 20 an hour per peer |
| Guest sessions | per IP address, as sign-ins |
| Signature age | 300 s old, 60 s ahead |
| Identity tokens | issued for 120 s, refused beyond 300 s; 30 a minute per person |
| Device lists through a hub | signed by the home, at most a day old |
| Who added whom, through a hub | signed by the adder's home, at most 7 days and an hour old |
| Files | 10 per message, each at most the upload limit (25 MB by default) |
| A conversation's items handed out at once | 200 |
| Outbox | 7 days per item, waits up to an hour; up to 8 peers at once, the due ones first |

The guarded client used for every request between instances resolves the
name once, connects only to public addresses, and follows no redirects
(security.md, section 4).

## 13. Versions

The card lists the versions an instance speaks; routes carry theirs
(`/api/federation/v1/`). A receiver must ignore fields it doesn't know.
Adding a field or a route keeps version 1; removing or changing one makes
version 2. An unknown inbox kind is refused with 422 `unknown_kind`.

## 14. Cases

`design/federation/` has the cases, written from fixed keys by
`design/federation/cases.exs`:

- `signature.json`: two keys of `a.example` (the second one a rotation of the
  first) and one of `b.example`, each with its seed; signed requests with their
  exact headers and signature base; requests that must be refused, each with
  its reason; a key rotation's message and signature.
- `identity-token.json`: an identity token, its header and claims, and claims
  that must be refused, with their reason.
- `device-list.json`: a device list signed by its home, its bytes and the
  message signed, and lists that must be refused (another person, another
  key, too old, from the future), with their reason.
- `group-add.json`: who added whom to a group, signed by the adder's home,
  its bytes and the message signed, and ones that must be refused (another
  person adding, another group, another key, too old, from the future), with
  their reason.

The backend checks itself against them
(`backend/test/dissonance/federation_cases_test.exs`), and so does a second
implementation in Node that shares no code with it
(`node design/federation/check.mjs`). An implementation in another language
should do the same.
