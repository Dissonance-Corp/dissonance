# End-to-end encrypted messages: design

**English** · [Português (Brasil)](pt-BR/e2ee.md)

**Status:** built in the server, the native app (since 0.11.0) and the web:
messages and their files, safety numbers, the backup and the account key,
and encrypted calls (experimental until an independent review, section 11).
The decisions in section 2 were agreed on 2026-11-15. The prototype
([`desktop-native/prototypes/e2ee`](../desktop-native/prototypes/e2ee/README.md))
checked the points the first version of this page left open; section 13 says
what it found and what changed here because of it. The shared crate is
[`desktop-native/crates/dissonance-e2ee`](../desktop-native/crates/dissonance-e2ee/README.md).

This page says what end-to-end encryption (E2EE) will protect in Dissonance,
what it will not, how it works, and in which order it is built. It is written
before the code so the design can be reviewed on its own.

---

## 1. Goal

In an encrypted conversation, the server stores and relays messages and
files that it cannot read. Only the devices of the people in the
conversation hold the keys. Whoever runs the instance, or gets a copy of its
database, backups or disk, sees ciphertext.

This matters more in Dissonance than in a central service: every instance is
run by someone the users know, and the code is open, so "trust the operator"
is a weaker answer here.

## 2. Decisions

| Question | Decision |
| --- | --- |
| What is encrypted | Direct messages and group DMs (up to 10 people). Server channels are not. |
| Protocol | MLS ([RFC 9420](https://www.rfc-editor.org/rfc/rfc9420)) |
| Implementation | One Rust crate built on [OpenMLS](https://github.com/openmls/openmls), used by every client: linked into the native app, compiled to WebAssembly for the web, Electron and mobile |
| On or off | Per conversation, turned on by a member. One way: it cannot be turned off. Default for new conversations once it is stable. Until native 0.11.0, which reads encrypted messages, the web app only offered to turn it on to someone who asked for that in Settings › Sessions (the web is deployed on every merge, and an app from before encryption can only say "update to read this"); now both apps offer it in every direct message. The confirmation says that it is experimental (section 11). |
| History on a new device | None in the first release. Backup under a recovery key in the second. |
| Verifying contacts | Notices when someone's devices change in the first release. Safety numbers right after. |
| Calls | The passphrase mode stays for voice channels and comes to the web. Keys from the MLS group for calls inside an encrypted conversation come later. |

**Why MLS.** It is an IETF standard made for groups. Each device is its own
member, so several devices per person need nothing extra. Removing a device
or a person changes the group key, and so does every update, which gives
forward secrecy (old keys are deleted, so today's keys don't open
yesterday's messages) and post-compromise security (a stolen key stops
working after the next update). The alternative, Signal-style sessions
between every pair of devices, is simpler for two people but needs extra
machinery for groups and for several devices.

**Why one implementation.** Two implementations of a cryptographic protocol
drift apart, and each mistake is a security bug. One crate also means one
thing to audit.

**Why not server channels.** A channel has many members, roles decide who
reads, and newcomers expect the history. That is a different design (and a
different promise) from a conversation between a few people.

## 3. What is protected, and what is not

**Protected, in an encrypted conversation:**

- The text of messages and edits, and the content of attachments with their
  file name, type and dimensions: unreadable for the server, its database,
  its backups and whoever runs it.
- A device that left the conversation (signed out, session revoked, person
  removed) cannot read what is sent after its removal.
- Stealing a device's current keys does not give the keys of earlier
  messages. (What that device already decrypted and kept on its disk is
  another matter: see section 8.)

**Not protected:**

- **Metadata.** The server still knows who talks to whom, when, how often,
  the size of each message and file, who is in a group, the group's name and
  icon, which messages are pinned or deleted, typing and presence.
- **A server that lies about devices.** The server is the directory of
  public keys, so it could add a device of its own to someone's list.
  Section 6 says how this is noticed (first release) and prevented
  (verification).
- **A server that sends a modified web app.** The browser runs the
  JavaScript the server delivers. A server that wants to read messages can
  deliver code that leaks the keys. The native app does not have this
  problem: it is a signed binary built from public source. The web is the
  convenient client and the native app is the one to trust when it matters.
- **The device itself.** Malware, an unlocked computer, or someone else's
  access to the operating system account.
- **The other people in the conversation.** They can copy, screenshot or
  report what they receive.
- **Server channels, polls and everything outside encrypted conversations.**

The apps must say this in plain words where encryption is turned on. A lock
icon that promises more than this list is worse than no lock.

## 4. How it works

### 4.1 The pieces

- **Device.** One installed app or one browser profile, signed in. Each
  device makes its own signing key pair (Ed25519) the first time it signs
  in, and never sends the private part anywhere.
- **Key packages.** Small signed bundles a device publishes in advance, each
  good for one use. Whoever wants to add that device to a conversation takes
  one from the server. This is how a device is added while it is offline.
  A key package is valid for 84 days, so a device replaces the ones nobody
  took. It also publishes one "last resort" package, which can be used more
  than once, for when the others ran out.
- **Group.** Each encrypted conversation is one MLS group. Its members are
  devices, not people: a two-person DM where each has a phone and a PC is a
  group of four.
- **Epoch.** The group's key generation. Every change of members (a commit)
  starts a new epoch with new keys.
- **Server.** It keeps the public keys and key packages, stores ciphertext,
  and puts everything a conversation receives in one order. It never holds a
  private key.

Ciphersuite: `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`, the one every
MLS implementation must support. It is recorded in the group, so a later
version can choose another without breaking old conversations.

### 4.2 Turning encryption on

1. A member chooses "encrypt this conversation". Their app asks the server
   for the devices of every member and one key package for each.
2. If some member has no device that supports encryption, the app says who,
   and stops. Nobody is left out silently.
3. The app creates the group, adds every device, and sends the server the
   commit and one welcome message per device.
4. The server marks the conversation as encrypted (the protocol version and
   the first epoch) and from then on refuses plaintext in it.
5. Each device receives its welcome and joins. Messages from before stay as
   they were, readable by the server; the apps show a line where encryption
   started.

### 4.3 Sending and receiving

The sender's app builds an envelope (section 5), encrypts it as an MLS
application message and sends the ciphertext with the epoch it was made in.
The server gives every item of a conversation, message or commit, the next
number in **one sequence per conversation**, and:

- refuses a message whose epoch is not the conversation's current one (the
  app catches up and sends it again);
- accepts one commit per epoch: the first wins, the other gets a conflict,
  catches up and tries again.

Each device reads the sequence in order from the last number it processed
and never skips. Because of that order it does not need to keep keys of past
epochs, which is what makes forward secrecy real.

The same goes for what a device sends. A commit travels with the group
information of the epoch it starts, and its author applies it only when the
server relays it back, in its place in the sequence: applied at once, it
would lock its author out of a message that reached the server just before
it. A message waits the same way, in an outbox on the device, until it comes
back with the number and the id the server gave it.

The server does not parse MLS in the first release: it stores opaque bytes
and trusts the epoch the client declares. A member who lies about it can
only break a conversation they are in, and the apps reject anything that
does not verify. For that case, and for any state that cannot be repaired,
there is "reset encryption": a new group for the same conversation, shown to
everyone as a notice.

### 4.4 Devices and people coming and going

| Event | What happens |
| --- | --- |
| New device of a member | It joins each of its conversations by an external commit, using the public group information the server keeps (every commit uploads a fresh copy). The others see a notice. |
| Sign out | The device asks to leave its groups and deletes its keys and its local store. The next app of any member that comes online commits the removal (in MLS a member cannot remove itself alone). |
| Session revoked or expired | The server stops listing the device and stops delivering to it. Nothing in the sequence says so, so the apps compare the group with the server's list when a conversation is opened, when the group changes, and every ten minutes of use: the first to notice commits the removal. |
| Person added to a group | The app of who adds them commits their devices in, along with the existing "add member" request. |
| Person removed or leaving | The app of who removes them commits all their devices out, along with the request. Someone who leaves asks to leave, and the next app of a member who stays commits it. |
| No change for a while | Each app refreshes its own keys in its groups now and then (an empty commit), so a key stolen earlier stops working. |

The membership the server shows (the member list, the "Ana added Bruno"
lines) stays as it is today, written by the server. The MLS group is what
decides who can read. If the two disagree, the app shows a warning instead
of hiding it.

A request to leave has to be committed before anyone who saw it writes
again: MLS does not let a member send past a proposal. So the first app that
is about to send a message commits it, and then sends.

## 5. The message envelope

What is encrypted is a small JSON document with a version:

```json
{
  "v": 1,
  "type": "text",
  "text": "see you at 9",
  "attachments": [
    {
      "url": "/uploads/a/3f0c….bin",
      "key": "base64, 32 bytes",
      "sha256": "base64, of the encrypted file",
      "name": "map.png",
      "contentType": "image/png",
      "size": 48213,
      "width": 800,
      "height": 600
    }
  ]
}
```

- `type` is `text` or `edit` (with the id of the message it replaces) in the
  first version. Unknown types are shown as "update the app to see this
  message", never dropped.
- Deleting, pinning and replying stay as server-side facts (who, which
  message), as today. A delete also erases the ciphertext on the server.
- The ciphertext is padded to a multiple of 256 bytes, so its length says
  less about the text: every message up to about 140 characters has the same
  size on the wire.
- The exact fields, with examples every client must read the same way, live
  in `design/e2ee/envelope.json`, like the markdown and command cases.
- The app checks what it decrypts, as the server did when it could read the
  message: at most 4000 characters of text and 10 files, and a file's address
  must be an upload of its own server (`/uploads/…`). Without that last
  check, a message could make every reader's app fetch any address.

## 6. Trusting keys

The server hands out everyone's public keys, so the question is how a person
knows the keys are really their friend's.

- **First release: notice on change.** The app remembers the devices it has
  seen for each contact. When a device is added or removed, the conversation
  shows a line ("Ana added a device"). A device nobody recognizes is the
  sign that something is wrong.
- **Right after: safety numbers.** A number (and QR code) computed from the
  keys of both sides, compared in person or over another channel. Once
  compared, a later change is shown as a warning, not just a line.
  The construction is Signal's numeric fingerprint, over a person's set of
  device keys (`dissonance_e2ee::safety`, with cases in
  `design/e2ee/safety.json`): each person gets 30 digits, and the number is
  both people's digits, the smaller account id first, so both read
  the same 60. The keys are taken from the conversation's MLS group, not from the
  server's list. Until the account key exists, a new device of either person
  changes the number. A device of one's own changes only one's own half, so
  what an app keeps when its person says "it matched" is the other person's
  half: a change on their side is told once, as a warning line, and the
  person compares again.
- **With the backup: an account key.** Each person gets a signing key of
  their own that signs their devices, kept under the recovery key. Contacts
  then verify the person once, not every device, and a device the server
  invents is rejected because it lacks the signature. (The device record does
  not have a field for this signature yet; section 15 adds one.)

## 7. Attachments

- The app makes a random 256-bit key per file and encrypts it with
  AES-256-GCM, in pieces of 64 KiB chained with the STREAM construction (the
  RustCrypto implementation), so a piece that was changed, dropped, repeated
  or moved, or a file cut short, does not open. The layout is one version
  byte, seven random bytes, and the pieces with their tags; it is described,
  with cases any implementation can check itself against, in
  `design/e2ee/attachment.json`.
- It uploads the result as opaque bytes. The server cannot see the type, so
  it skips type detection, image optimization and thumbnails, and applies
  one size limit.
- The key, the hash of the encrypted file, the name, type and dimensions
  travel inside the message envelope. A device checks the hash, then
  decrypts.
- The type in the envelope is the sender's word, and the server's rules for
  uploads (no SVG, no HTML, nothing served as a page) never see it. The web
  keeps it only for what a browser merely paints or plays: raster pictures,
  audio and video (`frontend/src/e2ee/fileTypes.ts`). Any other file is
  `application/octet-stream`: offered as a download, never opened by the
  app. A decrypted file is a `blob:` address of the app's own origin, and
  one typed SVG or HTML, opened in a tab, would run its scripts as the app.
- The message also says, outside its ciphertext, which uploads it holds
  (their paths on the server). The server deletes an upload that no message
  refers to, and a message's files with the message, and it cannot read the
  paths in the ciphertext. It learns from this how many files a message has
  and how big they are, which the uploads themselves already showed it.
- A file is sealed and opened whole, in memory: an upload is at most 25 MB.
  The layout allows doing it piece by piece later, without changing.
- On the server (`Dissonance.E2ee.Attachments`): the app uploads the sealed
  file as `application/octet-stream`, which is stored as it came, and sends
  the upload's path with the message. The server keeps it on the message as
  an attachment it knows nothing else about, so the upload sweeper, deleting
  the message and signed links treat it like any other. With signed links
  on, the stored path is a new, private one: to download a file, an app
  takes the link from the message as the server serves it (the attachments
  are in the order of the envelope's), not the path inside the envelope. The
  hash in the envelope is what says the download is the right file.
- Images are resized on the device before encrypting (the web already does
  this in `frontend/src/lib/imageOptimize`).
- Signed attachment links (`Dissonance.AttachmentLinks`) keep working: they
  protect the download of the ciphertext.

## 8. Keys and history on the device

Today neither client keeps messages: both ask the server for the history
every time. MLS deletes a message's key after using it, so an encrypted
message can be decrypted once. **Each client needs a local store** with the
decrypted messages of encrypted conversations (including the ones it sent,
which it cannot decrypt back) and the MLS state.

| Client | Keys and state | Local store |
| --- | --- | --- |
| Native | A random store key in the OS keychain, one per account, next to the session token (`dissonance-core/src/secrets.rs`) | A SQLite file per account in the app's data folder (`e2ee/<account>.db`). The app encrypts each value with the store key before writing it (XChaCha20-Poly1305; not SQLCipher: see section 13). Ids and sequence numbers stay readable: the server knows them anyway |
| Web, Electron, mobile | A non-extractable WebCrypto key in IndexedDB that encrypts the MLS state | IndexedDB, encrypted with the same key; the app asks the browser for persistent storage |

- Clearing the browser's data, or losing the keychain entry, makes that
  install a new device: it joins again and sees no earlier messages (until
  the backup exists).
- Signing out erases the local store.
- A browser can have several tabs of one account open, and two engines on
  the same device state would each advance it their own way. So only one tab
  runs the engine: the one that holds the account's lock (Web Locks). The
  others ask it, and are told what changed. When it closes, another takes
  over from the store, as the same device. A browser without Web Locks,
  IndexedDB or WebCrypto does not run the engine at all.
- The MLS state is a key-value map. The apps write the entries that changed,
  not the whole map, and write them **before** sending the message they
  belong to: a crash must never leave the server ahead of the device.
- Search in encrypted conversations runs on the local store.
- The first release keeps history only on the devices that were there. The
  second adds the backup: message keys and the account key encrypted under a
  **generated** recovery key (not a password someone chose), shown once for
  the person to write down.

## 9. Features that read the text today

| Feature | Today | In an encrypted conversation |
| --- | --- | --- |
| Push notifications (`Dissonance.Push`) | The body is the start of the message | The author's name and a fixed text ("New message") |
| Conversation list preview | The server sends the last message | Filled in by the app from its local store |
| Link previews (`Dissonance.LinkPreviews`) | The server fetches the page | None at first. Later, made by the sender's app and sent inside the envelope |
| Reports (`Dissonance.Reports`) | The server copies the message and the ones before it (50 in all) | The reporter's app sends the decrypted text, marked as provided by the reporter. Later, verifiable with the sender's signature |
| Reminders (`Dissonance.Reminders`) | The server keeps a preview of the text | The server keeps the message id only; the app shows the text |
| Search | Server channels only | On the device, over the local store |
| Polls in DMs | Stored by the server | Not available until they are encrypted too, so nothing unencrypted shows under the lock |
| Usage numbers (`docs/analytics.md`) | Counts, authors and times | Unchanged: they never read content |
| Old apps | — | The server sends a fixed text in place of the content: "Encrypted message. Update Dissonance to read it." |

## 10. Where it lands in the code

| Area | Where | What |
| --- | --- | --- |
| Shared crypto | `desktop-native/crates/dissonance-e2ee` (and `dissonance-e2ee-wasm`, its WebAssembly package), test vectors in `design/e2ee/` | Groups, envelope, attachment encryption, safety numbers, and the engine: when to ask the server, what to save, what to do when the server says "not now". No UI; each client brings how it reaches the server and where it stores things. Built for the native app and as a WebAssembly package |
| Devices and key packages | new backend context next to `Dissonance.Accounts.Session` | A device belongs to a session; key packages are handed out one at a time; limits on how fast they can be taken |
| Storage | `Dissonance.DirectMessaging` (`Conversation`, `DirectMessage`) | Protocol version, epoch and sequence on the conversation; ciphertext, epoch and sender device on the message; plaintext refused when encrypted |
| Relay | `DissonanceWeb.DmChannel`, `DmEvents`, `DmController` | Ciphertext in and out, the single order, one commit per epoch, welcomes on each person's own topic |
| Native app | `dissonance-core` (`session.rs`, `store.rs`, `secrets.rs`), `views/chat.rs` | Encrypt and decrypt where DMs are sent and received, the local store, the lock, notices and "could not decrypt" |
| Web app | `frontend/src/e2ee` (the package, the browser's store, the worker, `session.ts`, `dm.ts`), `frontend/src/hooks/useDmChannel.ts`, `components/dm/EncryptButton.tsx` | The same, with the crypto in a Web Worker |
| Calls | `dissonance-core/src/voice.rs`, the web's LiveKit room | The web gets the passphrase mode native already has |

The web build must not compile Rust every time (each server builds the web
app itself when it updates). The WebAssembly package is built when the
crate changes, on a maintainer's machine (a clean
build takes one to three minutes), and committed next to the web app's
source together with a hash of the sources it was built from. The web's CI
only compares that hash with the source, which takes seconds.
`node frontend/scripts/build-e2ee.mjs` builds it into
`frontend/src/e2ee/pkg`; a test of the web app and one of the crate fail
while the hash does not match the code.

## 11. Rules for the implementation

- **No cryptography of our own.** Protocol and primitives come from OpenMLS
  and the crypto libraries it builds on. Our code is the envelope, storage
  and transport.
- **Private keys never leave the device** and are never sent to the server,
  logged or included in diagnostics.
- **No plaintext in logs.** That includes the browser console: the web logs
  incoming DM payloads today (`useDmChannel.ts`), which stops for all DMs.
  In the native app, a command prints as its name only, so the text typed in
  an encrypted conversation and the backup's recovery key cannot reach the
  log file (up to 0.25.0 a command dropped while disconnected was logged
  whole; see [security.md](security.md), section 5).
- **Identities are checked.** In MLS a device states who it is. Whenever a
  device joins or a commit arrives, the app checks each member's identity and
  signing key against the server's device list, and shows what does not
  match.
- **No silent downgrade.** An encrypted conversation never accepts or shows
  plaintext as if it were encrypted. Both the app and the server refuse it.
  In the native app that does not depend on the server's word:
  - **Which conversations are encrypted is kept on the device**
    (`encrypted_conversations` in its store, and `Store::known_encrypted`):
    the ones the server's list said so at some point, and the ones the device
    holds something of. Encryption is never turned off, so a conversation
    listed later as a plain one, or left out of the list, stays encrypted
    here: what is typed goes encrypted or not at all, a call takes its key
    from the group, and the lock stays on the screen. The device reads them
    from its store as soon as the store opens, before the server is asked
    anything: if the device then fails to open (the server refuses it, or is
    unreachable), they stay encrypted and what is typed in them is refused.
    Signing out forgets; a new device on the account learns again from the
    first list it gets.
  - **Text never goes plain to it by another door.** The first message from a
    profile and a poll's announcement go through the same encrypted send as
    the composer.
  - **Plain text is not shown as part of it.** A written message that arrives
    without encryption, or sits in the history after an encrypted one, shows
    as a note saying so, without what it says. What was written before the
    conversation was encrypted stays readable.
  - **The server does not change an encrypted message's text.** Its
    `message_edited` is taken only for a message that is not encrypted; an
    encrypted one is edited through the conversation's sequence, by its
    author's device.
  - **Nor does it add link previews to one.** Its `message_embeds` is taken
    only for a message that is not encrypted, and the previews and picture
    links in the server's copy of an encrypted message are dropped when the
    app fills in its text. Up to native 0.27.1 they were shown under the
    decrypted text. The web client also ignores `message_edited` and
    `message_embeds` for an encrypted message.

  What this does not cover: a server that lists a conversation as plain to a
  device that never saw it encrypted (a new install), and plain text placed
  in the history before the first encrypted message of a page.
- **Failures are visible.** A message that cannot be decrypted shows as such,
  with a way to retry. It is never hidden.
- **Everything has a version:** the envelope, the protocol name on the
  conversation, the ciphersuite in the group.
- **Secrets are wiped from memory** when no longer needed (`zeroize`).
- **Dependencies are few and pinned.** Lockfiles are committed; `cargo audit`
  and `npm audit` run before each release.
- **Tests:** shared vectors in `design/e2ee/` read by both clients; a test
  where the native build and the WebAssembly build talk to each other; backend
  tests for ordering (two commits in one epoch, a stale message) and for key
  packages (never handed out twice).

For an open-source project:

- The design is public and nothing depends on the code being secret.
- `SECURITY.md` at the root, with a private way to report a vulnerability,
  goes in before the first encrypted release.
- The git history is scanned for secrets before the repository opens.
- Releases are signed, and reproducible where possible, so people can check
  that the app they run was built from the source they read.
- The feature is called **experimental** in the apps and in
  [security.md](security.md) until someone independent has reviewed it.

## 12. Order of work

One pull request (or a few) per step, backend first, then native, then web.

1. This document.
2. Prototype of the shared crate: a group, a message and a device change
   between a native build and a WebAssembly build. **Done:**
   `desktop-native/prototypes/e2ee`, results in section 13.
3. Shared crate, with test vectors. **Done** for groups, key packages, the
   device list checks, the envelope and saving the state:
   `desktop-native/crates/dissonance-e2ee`. Encrypting attachments and safety
   numbers are added to it in their own steps (7 and 8).
4. Backend: devices, key packages, encrypted storage, ordering. **Done:**
   `Dissonance.E2ee` and `Dissonance.E2ee.Conversations`; the API is in
   section 14. Reports of encrypted messages (the reporter's app sending the
   text) come with the clients. **Done** with federation step 9: the
   reporter's app sends what it read of the copy's encrypted messages
   (`texts` on `POST /api/dm/:id/report`), which the copy keeps marked
   `provided`; the report dialog says so first.
5. Native: local store, one-to-one DMs, then groups. **Done for text
   messages**, in one-to-one conversations and groups (`dissonance-core`,
   module `e2ee`, and the conversation screen):
   - a lock in the conversation's header turns encryption on, after a dialog
     that says what it protects and what it does not; it stays closed from
     then on;
   - messages and edits are encrypted on the way out and shown from the
     local store; a message this device cannot show says why (sent before it
     joined, could not be decrypted, sent by a newer app);
   - a line in the conversation when a device joins or leaves, and a warning
     line when one that should not be there was removed;
   - signing out leaves the groups and erases the store and its key.

   Files cannot be sent in an encrypted conversation yet (step 7).
6. Web: the same through WebAssembly (Electron and mobile come with it).
   **Started:** the engine the native app runs moved into the shared crate
   (`dissonance_e2ee::engine`), and so did the server's API
   (`dissonance_e2ee::rest`), so the web runs the same logic instead of a
   second copy of it. The WebAssembly package exports it as `Engine`: a page
   brings one function that makes a request and a store. It runs the native
   app's flows against the real server from Node, and shares a conversation
   there with a native app's engine. The package is in the frontend
   (`frontend/src/e2ee`), with the browser's store (IndexedDB, each value
   sealed with a WebCrypto key that cannot be exported), the worker that
   keeps one engine per account across tabs, and the page's client.
   **Done:** the screens. An encrypted conversation has a lock in its header;
   its messages are sent, edited and read through the engine; a message this
   browser has no text for says why; changes to the conversation's devices
   show as lines; the conversation list shows the text this browser has.
   Text only, as on the native app. It ran in Chromium through the screens:
   two people, an edit, two tabs, a closed tab, a reload, a second browser of
   the same person. Turning it on was behind a switch in Settings › Sessions
   until native 0.11.0 could read encrypted messages; the switch is gone.
7. Attachments. **Done:** the layout of an encrypted file in the shared
   crate (`dissonance_e2ee::attachment`), with its cases and a second
   implementation that agrees with it byte for byte, and the engine telling
   the server which uploads a message holds. The server keeps a message's
   files on it. The native app sends and opens files in encrypted
   conversations: a picture shows in place, decrypted in memory; another file
   is decrypted when the person saves it, into the downloads folder. The web
   does the same in its encryption worker: pictures, audio and video show
   from memory (`blob:` addresses), another file is decrypted when
   downloaded, and a picture is made smaller before it is encrypted. A native
   app and the web read each other's files.
8. Device notices, then safety numbers. **First release, experimental.**
   **Started:** safety numbers in the shared crate, with their cases and a
   second implementation in plain Node; the engine computes them from the
   group, keeps whom the person verified, and tells when a verified person's
   devices change. Native and web compute the same number against the real
   server. The native app shows them: the lock in an encrypted conversation's
   header opens each other person's number, with the way to say it matched.
   The web shows the same screen from its lock. Next: a QR code to scan
   instead of reading the digits.
9. Recovery key, backup and account key. **Second release.** Designed in
   section 15. **Started:** the backup's keys and records in the shared
   crate, the server's part, the engine's (uploading, opening on a new
   device, the browser's and the native app's stores), and the screens of
   the web and of the native app. The account key: its keys and signatures
   in the shared crate, the server's part and the engine's (both apps sign,
   check signatures, keep devices without one out, and compute safety numbers
   from the account key), and what the screens say about it. Step 9 is
   complete.
10. Calls: passphrase mode on the web; later, keys from the group.
    **Started:** the web joins encrypted voice channels with the same
    passphrase as the native app (LiveKit's PBKDF2 key, the same on both),
    from the channel's menu; the passphrase stays in the browser, sealed like
    the encryption store. Calls inside an encrypted conversation, with keys
    from its group (section 16): built in both apps. Step 10 is complete.

## 13. What the prototype settled

The prototype is in `desktop-native/prototypes/e2ee`; its README has the
commands and all the numbers. It ran on Windows, in Node and in Chromium.

**Confirmed:**

- **One crate for every client.** The same code builds for the native app
  and for WebAssembly, and the two builds exchange messages, device changes
  and saved state in both directions.
- **OpenMLS in WebAssembly, in a Web Worker.** The package is 1.6 MiB, 393
  KiB with brotli: small enough to load only when an encrypted conversation
  is opened. It loads in about 15 ms; creating a group takes about 15 ms and
  a message 0.2 ms. Its state stays in IndexedDB under a WebCrypto key that
  cannot be exported, and survives closing the browser.
- **External commits for a member's new device.** They work with nobody else
  online. The server keeps the public group information of each conversation
  (1 to 4 KiB), and whoever commits uploads a new copy.
- **The ordering rules of section 4.3.** A commit for a past epoch is
  rejected by every device, and a message from a past epoch cannot be read
  after the next commit, so the server must refuse both.
- **Padding:** a step of 256 bytes (section 5).

**Changed by the prototype:**

- **No SQLCipher** (section 8). It needs OpenSSL built from source, which
  failed on the Windows build machine for lack of a full Perl, and would be a
  new requirement for every build and every contributor. Plain SQLite builds
  with nothing extra; the app encrypts the values.
- **The state is written entry by entry**, before the message is sent
  (section 8). Saving the whole state on every message does not scale past a
  few conversations.
- **Identities must be checked against the device list** (section 11). MLS
  alone accepts whatever a device says about itself.

**Still to settle:**

- On the web, only one-to-one conversations ran through the screens, and a
  native app and the web have shared a conversation at the level of their
  engines (step 6), not yet with both apps on screen.
- Firefox, Safari and the mobile WebView: only Chromium ran. Chromium did not
  grant persistent storage when asked, so an install whose browser data was
  cleared has to be handled as a new device from the start. (Step 6.)
- The native build on Linux and macOS: no problem is expected (the crate
  compiles to WebAssembly without a C compiler), but only Windows ran. The
  crate is in the app's workspace, so the Linux release job runs its tests.
- The committed WebAssembly package is a binary nobody can review by
  reading. The hash next to it says which sources it claims to come from,
  not that it does: the check is building it again and comparing, and the
  build is not reproducible byte for byte yet.
- Key packages are valid for 84 days. The native engine tops them up as
  they are used, but does not yet replace the ones that are about to expire.
- When a person is added to or removed from a group, the server changes the
  member list and the apps then commit the change to the MLS group. Between
  the two, a removed person's devices are still in the group, but the server
  no longer delivers anything to them.

---

## 14. Server API

What the apps talk to (steps 5 and 6). Everything is under `/api`, for a
signed-in session. Bytes travel as base64. The server reads none of them.

`GET /health` lists the protocols a server can carry: `"e2ee": ["mls1"]`.
An app offers encryption only if it knows one of them.

### Devices and key packages

A device is a session that registered its public signing key. It ends with
the session (sign out, revoked, expired), and its key packages with it.

| Route | What |
| --- | --- |
| `GET /e2ee/device` | This session's device; `404 no_device` if it has none |
| `POST /e2ee/device` | Registers it: `{"id", "signatureKey"}` (32 bytes). `id` is a UUID the app chose: a device signs its identity, `user/device`, before it can ask for one (`user@domain/device` for someone of another instance than the conversation's hub: [federation.md](federation.md) 9.3, `design/e2ee/identity.json`). The same again answers the same device; another key or id, or an id in use, is `409 device_exists`. After its session ended, an app registers the same id and key and goes on as the same device |
| `DELETE /e2ee/device` | Stops being a device |
| `POST /e2ee/device-signatures` | `{"signatures": [{"device", "signature"}]}`, at most 100: signatures of the account's devices by its account key (section 15), all stored or none. The server checks each against the account key; `409 no_account_key`, `422 invalid` |
| `GET /e2ee/key-packages` | `{count, lastResort, max}`: what the server still holds, to top up |
| `POST /e2ee/key-packages` | `{"keyPackages": […], "lastResort"}`: adds one-time packages (at most 100 held), replaces the last-resort one |
| `GET /dm/:id/e2ee/devices` | The devices of everyone in the conversation, as `{user, device, signatureKey, accountSignature, accountKey}` (the last two null for someone without an account key): what an app reviews its group against |
| `POST /dm/:id/e2ee/key-packages` | `{"devices": [ids]}`: one key package for each, as `{user, device, signatureKey, keyPackage, lastResort}`; `missing` lists the ones that got none |

### Conversations

| Route | What |
| --- | --- |
| `GET /dm/:id/e2ee` | `{protocol, generation, group, epoch, seq, since, groupInfo}`, or `null` when the conversation is not encrypted |
| `POST /dm/:id/e2ee` | Turns encryption on: `{"generation": 0, "epoch", "groupInfo", "welcome", "devices": [ids]}`. `409 conflict` with the state if someone did it first; `422 members_without_devices` with who. On an encrypted conversation, `generation` + 1 resets it (a new group) |
| `GET /dm/:id/e2ee/events?after=<seq>&limit=<n>` | The sequence after a number, in order: `{events, hasMore, state}` |
| `POST /dm/:id/e2ee/events` | Adds to the sequence (below) |
| `GET /e2ee/welcomes` | Welcomes waiting for this device: `{id, conversationId, generation, seq, welcome}`. It reads the sequence after `seq` |
| `DELETE /e2ee/welcomes/:id` | The device joined: the server drops the welcome |
| `GET /e2ee/backup` | The account's backup (section 15): `null`, or `{version, wrappedRoot, accountKey, records, bytes, maxBytes}` |
| `PUT /e2ee/backup` | `{"version": 1, "wrappedRoot", "accountKey"}`: starts it, or keeps its records and stores the root key wrapped under a new recovery key. `accountKey` (32 bytes) can be left out to keep the one there; another one voids the signatures of the account's devices |
| `DELETE /e2ee/backup` | Turns it off: deletes it, every record, the account key and the signatures made by it |
| `POST /e2ee/backup/records` | `{"records": [{"id", "data"}]}`, at most 100, written together or not at all; `data` null removes a record. An id is 1 to 200 printable ASCII characters, a record at most 64 KiB. `409 no_backup`; `413 backup_full` with `maxBytes` (`E2EE_BACKUP_MAX_BYTES`, 100 MB by default) |
| `GET /e2ee/backup/records?after=<seq>&limit=<n>` | Records written after a number, in the order written: `{records: [{id, data, seq}], hasMore}`. A record written again moves to the end |

The group's id is `<conversation id>:<generation>`. What is sent to
`POST /dm/:id/e2ee/events`, always with `generation` and the `epoch` it was
made in:

| `kind` | Also | What the server does |
| --- | --- | --- |
| `message` | `data`, `replyToId`, `attachments` | Creates the message (who, when, what it replies to) and numbers it. `attachments` is the list of paths (`/uploads/<uuid>.bin`, at most 10) of the encrypted files it holds, uploaded before as `application/octet-stream`: they become the message's attachments, with a neutral name and type |
| `edit` | `data`, `messageId` | The author's only. Marks the message as edited and numbers the edit |
| `proposal` | `data` | Numbers it (a request to leave) |
| `commit` | `data`, `groupInfo`, and `welcome` with `devices` when it adds some | Numbers it, starts the next epoch, keeps the group information, leaves the welcomes |

- `201` with the item: `{seq, generation, kind, epoch, data, senderId,
  senderDevice, messageId, message, insertedAt}`.
- `409 wrong_epoch`, with the conversation's state: it was not made in the
  current epoch, or another commit won it, or the group was reset. The app
  reads the sequence up to there and sends again.
- `409 not_encrypted`, `404 no_device`, `403 not_friends` (messages and
  edits only: commits and proposals stay possible, so devices can leave).

### Across instances

A conversation with someone of another instance ([federation.md](federation.md)
section 9) uses the same routes. What changes for an app:

- The conversation says `e2eeRequired: true` and `hub` (the instance that
  hosts it; null when it is this one). Plain text is refused in it from
  the start: the app turns encryption on before the first message.
- Members (`GET /dm/:id`) and devices also have `person`, how the
  conversation names them (`user`, or `user@domain` for someone of another
  instance than the hub); devices also have `domain`. Items have
  `senderPerson`; `GET /dm/:id/e2ee` has `you`. An app gives the crate
  these names, and keeps showing people by their account id here.
- `GET /e2ee/key-packages` and the device's registration also say
  `federated: {count, lastResort, domain}` while the instance talks to
  others: a second set of key packages, published with
  `POST /e2ee/key-packages {"federated": true, …}`, whose credential is
  `user@domain/device`. It is what an instance hosting a conversation gets.
- Only the hub's people turn encryption on or reset it: `403 hub_only`
  elsewhere. `502 unreachable` when the hub does not answer.

### What the apps hear

- On `dm:<id>`: `e2ee_event`, each item as it is accepted.
- On `user:<id>`: `e2ee_welcome` (`{conversationId, device}`): a welcome is
  waiting for that device.
- A message also goes out as before (`new_message`, `new_dm`,
  `new_group_dm`) with `encrypted: true` and a fixed line in place of its
  text, for unread marks and for apps from before encryption. An app that
  decrypts ignores an `encrypted` `new_message` and takes the `e2ee_event`.
- Deleting and pinning work as before (`delete_message`, `pin_message` on the
  socket). Deleting also erases the ciphertext on the server.
- A plain `new_message` or `edit_message` in an encrypted conversation is
  refused with `encrypted`.

### What the server still sees

In an encrypted conversation the server keeps, in the clear: who sent each
message and from which device, when, what it replies to, whether it was
edited, pinned or deleted, and the size of everything. It does not keep the
text, the attachments' names or keys, or what an edit changed.

### Limits

- Sizes, before base64: a message or an edit 72 KiB, a proposal 16 KiB, a
  commit and the group information 128 KiB each, a welcome 256 KiB, a key
  package 4 KiB.
- Per person: messages and edits share the limits they always had; commits
  and proposals 60 a minute; taking key packages 30 a minute; turning
  encryption on or resetting it 20 an hour.

## 15. Backup and account key (step 9)

**Status:** decided on 2026-11-15, with the recommendations below: the
backup offered once after the first encrypted conversation and always in the
settings; an unsigned new device of someone with an account key kept out
until signed; the backup first, then the account key; nothing expires, and
the operator sets a size limit. **Built:** the keys and records in the shared
crate (`dissonance_e2ee::backup`), with cases in `design/e2ee/backup.json`
and a second implementation that agrees with them byte for byte; the server's
part (`Dissonance.E2ee.Backup`, routes in section 14); the engine's part
(below, "What the engine does"); the screens of the web and of the native
app (below, "Screens").

### What it is for

1. **History on a new device.** Today a device that joins an encrypted
   conversation sees nothing from before (it was not in the group), and a
   browser whose data was cleared starts over. With a backup, a new device of
   the same person gets the messages that person's other devices had read.
2. **One check per person, not per device.** Today a safety number covers
   every device of a person, so each new device changes it (section 6). With
   an account key, the number covers one key per person, which signs that
   person's devices.

### The recovery key

- 256 random bits made by the app, never a password a person chose. Shown
  once, as 52 characters of Crockford base32 in 13 groups of 4, for the
  person to write down or keep in a password manager.
- It never leaves the device that shows it, and the server never sees it.
  A device that knows it, or that already has the backup open, can make a
  new one (the old one stops working); there is no other way back in. Losing
  every device and the key means the backup cannot be read by anyone: the
  person can only start a new, empty one.

### Keys

```text
recovery key (256 bits, written down)
  └─ HKDF ─▶ wrapping key ── wraps ─▶ backup root key (256 bits, random)
                                        ├─ HKDF ─▶ record key   (seals each record)
                                        └─ HKDF ─▶ account key seed (the signing key, below)
```

- The **backup root key** is what encrypts the backup. The server keeps it
  only wrapped (XChaCha20-Poly1305) under the key derived from the recovery
  key. A new recovery key re-wraps the same root key: nothing else is
  encrypted again.
- Each device that has the backup open keeps the root key in its local store
  (sealed like the rest, section 8).

### What goes in the backup

- **Messages this person's devices decrypted**, as the local store has them
  (text, the keys of their files, edits): one record per message, sealed
  with the record key, its id as associated data. Not the lines about
  devices: they tell what happened to the groups of the device that saw it,
  and a new device has its own. Files are not copied: their keys are in the records, and
  the files stay on the server while their message exists (section 7).
- **Whom this person verified** (section 6).
- **Not the MLS state.** It is per device and is not meant to be copied: a
  new device joins the groups as a new member, as today.
- Each device uploads a record after it writes the message to its own store.
  The same message read by two devices of the person is the same record (the
  server keeps one).

### What the engine does

- **Records.** Each is JSON, sealed as `dissonance_e2ee::backup` says, under
  an id the server sees: `m:<message id>` holds
  `{"t": "message", "message": …}` (the message as the local store keeps it),
  `v:<account id>` holds `{"t": "verified", "user", "fingerprint"}`, and
  `check` holds `{"t": "check"}`. A message deleted, or a verification
  removed, removes its record.
- **Uploading.** With the backup open, the write that stores a message (or a
  verification) also queues its record, in the device's own store; reading
  and sending then upload what is queued, a few batches of 100 at a time, so
  a long history goes up bit by bit (the app calls `back_up` now and then to
  finish it). A failed upload stays queued and is tried again a minute
  later. A message this device could not decrypt is never uploaded: it
  would replace what another device of the person read.
- **Turning it on** makes the root key and the recovery key, stores the root
  key wrapped, writes the `check` record and queues everything the device
  keeps. It is refused when the account already has a backup: open it with
  the recovery key, or turn it off first.
- **Opening it** on another device: the recovery key unwraps the root key,
  and the device reads every record and writes what it lacks (a message it
  does not have or could not decrypt, a verification it does not have). What
  it has that the backup lacks is queued.
- **Turned off or replaced elsewhere.** The server answers `no_backup` to an
  upload once the backup is off: the device forgets the root key. When the
  backup was turned off and on again, the first record (the `check`) no
  longer opens with the root key a device has: asked for the backup's
  status, it forgets it, and the backup shows as locked there.

### On a new device

1. The app opens as a new device, as today.
2. It sees that the account has a backup and asks for the recovery key (it
   can be skipped, and asked again from the settings).
3. With the key it unwraps the root key, downloads the records, opens them
   and writes them to its local store. Encrypted conversations then show
   their history; what came in while the device was being set up arrives as
   usual.

### Screens

The same on the web and in the native app.

- **Settings › Sessions**, under end-to-end encryption, a card for the
  backup: off (turn it on), on (how much it holds out of what the server
  allows, what is still going up, a new recovery key, turn it off), or
  locked (the account has a backup this device cannot read yet: type the
  recovery key; "Lost your key?" turns it off, to start a new one).
- **The recovery key** is shown once, in groups of four, with a button to
  copy it; the dialog closes only after the person ticks "I saved my
  recovery key". A new key says the old one stopped working.
- **Asked once by the app itself**, per account and browser: the offer to
  turn the backup on, the first time an encrypted conversation is on
  screen and the account has no backup; and, in a browser of an account
  that has one, the request for the recovery key. Both can be put off ("Not
  now"); the card has both from then on. The native app keeps which it
  showed in its configuration file, the web in the browser.
- What a restore brings back shows in a conversation that is open, without
  reloading.
- Turning the backup on was never behind the switch that turning encryption
  on had in the web until native 0.11.0: a backup is useful to whoever
  already has encrypted conversations.
- **The account key on screen.** Each person's safety number says what it
  covers: all their devices (it comes from their account key), or their
  devices in the conversation (a new device of theirs changes it). On a
  device kept out until the recovery key is typed, the request for the key
  says so, and an encrypted message it cannot read says to open the backup
  instead of "sent before this device joined".

### The account key

- An Ed25519 key derived from the root key, so every device that opens the
  backup has the same one. Its public half goes to the server.
- Each device's signing key is **signed by the account key**. The server
  keeps the signature with the device (the device record has no field for it
  yet: one is added).
- Other people's apps, for a person who has an account key, accept only that
  person's devices with a valid signature. A device the server invents has
  none: it is removed with a warning, as an unlisted one is today.
- **Safety numbers use the account key** of a person who has one, and the
  set of devices of one who does not. When someone turns the backup on,
  their number changes once; people who had verified them see "changed" and
  compare again. After that, new devices of theirs no longer change it.
- A new device signs itself after the person types the recovery key. Until
  then, the others see an unsigned device of someone who has an account key:
  **(decided: kept out)** whether it is kept out of their conversations until signed
  (safer, but a new device reads nothing until the key is typed), or let in
  with a warning line.

### The account key, in detail

Built in the shared crate (`dissonance_e2ee::account`), with cases in
`design/e2ee/account.json` and a second implementation in plain Node that
agrees with them byte for byte. The server's part (section 14) and the
engine's are built as below; a device without the signature is removed with
the line about a device that should not be here (problem `unsigned`), and an
app that tries to encrypt a conversation from a device not signed yet is told
to open the backup first.

- **The key.** Ed25519 (RFC 8032), its 32-byte seed
  HKDF-SHA256(salt `dissonance-e2ee backup v1`, the root key, info
  `account`). A new recovery key keeps the root key, so it keeps the account
  key. Turning the backup off deletes the account key with it; a new backup
  has a new root key, and so a new account key.
- **A device's signature.** Ed25519 by the account key over
  `dissonance-e2ee device v1`, a zero byte, then the account id, the device
  id and the device's MLS signing key, each preceded by its length (2 bytes,
  big endian). It binds the key to that device of that account. Checked with
  Ed25519's strict rules.
- **The safety number** of a person with an account key is the construction
  of section 6 over that one key, with version 1 in the input instead of 0,
  so it is never the number of a set of devices.
- **Who signs.** The device that turns the backup on signs itself and the
  person's other devices that are in its groups at that moment (it already
  trusted them). A device that opens the backup with the recovery key signs
  itself. A device whose account has an account key and that has not signed
  itself (the backup is locked on it) joins no group until it does: the
  others would remove it.
- **The others' apps**, for a person with an account key, add only devices
  with a valid signature, and remove one in a group that has none (a line in
  the conversation says so, as for a device the server does not list). When
  someone's account key changes, those who verified them are told, as when
  their devices change today.
- **An account key that changes or goes is always told.** That someone *has*
  an account key is the server's word: it lists the keys. An app remembers
  the key it saw for each person, and when the list later shows another one,
  or none, the conversation gets a line about it (`AccountKeyChanged`: "The
  key that confirms Ana's devices changed or was removed. Check with them."),
  for everyone, not only for those who compared numbers (they get the line
  about the safety number instead). The line goes, once, to every encrypted
  conversation with that person the device is in, not only to the one where
  the change was seen: the server picks which conversation is looked at
  first, and the device it brings in may go to another. It is what turning
  the backup off or making a new one looks like, and also what a server does
  before putting a device of its own in under someone's name: the app cannot
  tell the two apart, so it never lets it pass unsaid.
- **Nothing is sent to a group that changed before it is looked at.** A
  commit is applied when it is read, and the review of who is in the group
  comes right after. If that review fails (the server did not answer), the
  conversation stays marked, and the app sends nothing to it until a review
  ends: a device that should not be there is removed before the next message
  is encrypted for the group. The mark is not saved, so after the app opens
  again every conversation counts as marked until its first review ends; a
  review that failed before a restart still holds the next message back.
- **The server** keeps the account's public key with the backup
  (`PUT /api/e2ee/backup` takes `accountKey`) and each device's signature
  with the device (a route takes signatures of the session's account, and
  checks them against its account key); the device list of a conversation
  gives both. It cannot make a signature, so it cannot add a device of its
  own under a key the others know; it can leave signatures out, which keeps
  a device out but adds none.
- **What this does not stop.** A server can stop listing someone's account
  key (or list one of its own, with signatures made by it) and then bring a
  device in under their name. The others' apps say that the key changed
  before, or as, that device appears; they do not keep it out, because an
  honest change looks the same to them. An app that the server still shows
  the real key to (the person's own, or anyone else's) removes that device
  when it next looks; one the server lies to as well does not, its own
  person's included: it reads the same list. Closing this needs a change of
  account key to be vouched for by a device the others already trust (a
  message inside the group, or a signature by the old key): not built, and
  one of the things to decide with the external review.

### Server

- `GET/PUT /api/e2ee/backup`: whether the account has a backup, the wrapped
  root key and its parameters, the account public key. Turning the backup off
  deletes everything.
- `POST /api/e2ee/backup/records` (a batch) and `GET
  /api/e2ee/backup/records?after=<cursor>` (pages): opaque records, at most a
  size each, kept per account.
- The device registration takes, optionally, the account key's signature.
- The server learns how many records an account has, how big they are and
  when they are written: the same as it already sees of the messages. It
  never sees the recovery key, the root key or what a record holds.

### What was decided (2026-11-15: the recommendations)

1. Backup on by default after the first encrypted conversation, with the
   recovery key shown then, or only when the person turns it on in the
   settings. Recommendation: offered once, with the key shown, and always
   available in the settings.
2. A new device of someone with an account key, before it is signed: kept
   out (recommended) or let in with a warning.
3. Order: the backup first (history on new devices), then the account key,
   as two series of pull requests. Recommendation: in this order. The backup
   is useful on its own, and the account key builds on its root key.
4. A limit per account on the backup's size (the server holds it), and
   whether old records ever expire. Recommendation: none expire; the limit is
   the same idea as uploads, set by the operator.

### Work, once decided

1. Shared crate: recovery key (encoding, derivation, wrapping), records,
   cases in `design/e2ee/`, and the engine's part (upload after writing, the
   restore).
2. Server: the backup routes, and the signature on devices.
3. Native and web: the settings screen (turn on, show the key, make a new
   one, turn off) and the restore on a new device.
4. The account key: signing devices, checking signatures, safety numbers on
   the account key.

### Not part of this

- The QR code of a safety number (section 6). On desktops it would mean
  pointing a webcam at another screen; it is more useful with a phone app.
  Left for when there is one.

## 16. Calls in encrypted conversations (step 10)

**Status:** decided on 2026-11-15, with the recommendations at the end: apps
that cannot encrypt calls get no token for a call in an encrypted
conversation; every such call is encrypted, with no switch; the call shows
the lock. **Built:** the exporter and the call key in the shared crate
(`Engine::call_key`, `call_key_if_encrypted`), the server's refusal
(`409 update_required` without `{"e2ee": "mls1"}`), and both apps: the key
at its epoch's slot, followed while the call goes on (the native app checks
its group every 2 seconds; the web when its engine reads a change). Voice
channels keep the passphrase mode (the web has it too); this is about
calls inside a direct message or group DM that is end-to-end encrypted.
Calls are between two people today: group DMs have none yet.

### What it is for

Today a call in an encrypted conversation is not encrypted end to end: its
audio and video go through LiveKit as they are, and whoever runs it could
listen. The conversation's group already gives every device of its people a
shared secret, so the call can be encrypted with it, with nothing to type.

### Keys

- **The call key** is an MLS exporter secret of the conversation's group
  (RFC 9420 §8.5): `export_secret("dissonance call v1", conversation id,
  32 bytes)`, from the group's current epoch. Every device in the group
  computes the same one; nobody else can, the server included.
- **Into LiveKit** it goes as a shared key, written as base64 text, so both
  SDKs derive the frame key the way they already do for passphrases (PBKDF2,
  the derivation the native app and the web share).
- **When the group changes during a call** (a device joins or leaves), its
  epoch changes and so does the key. Each app puts the new key at a new
  index in LiveKit's key ring (the epoch modulo the ring's size, 16) and
  sends with it; a frame says which index it was made with, so a device
  still on the old key keeps decrypting until it catches up. A device that
  left the group gets no later key: it stops hearing the call.

### What it protects, and what not

- Audio, video, screen shares and call chat, as with a passphrase.
- Not who is in the call, when, or for how long: the server sees that, as it
  does today.
- Safety numbers (section 6) cover calls too: the key comes from the same
  group the messages use.

### Apps that cannot do it

An app from before this would join unencrypted: it would hear nothing, and
the others would hear nothing from it. Two ways out:

1. The server gives a call token in an encrypted conversation only to an
   app that says it encrypts calls (the token request carries it), and the
   others see "update to join this call".
2. Old apps join anyway, and the call shows "not encrypting" next to them,
   as voice channels do with a passphrase mismatch.

### Decisions (2026-11-15: the recommendations)

1. Old apps: **(recommended) 1**, refuse them a token, or 2.
2. Every call in an encrypted conversation is encrypted, with no switch:
   **(recommended) yes**. A switch would be one more thing to explain, and
   the conversation already chose encryption.
3. The call shows that it is encrypted the way voice channels do (the lock
   in the header), **(recommended) yes**.

### Work, once decided

1. Shared crate: the exporter on `Device`, the engine's `call_key`, cases.
2. Server: the call token request says whether the app encrypts calls
   (if decision 1).
3. Native and web: join with the key, change it when the epoch changes, the
   lock in the call, "update to join" for old apps.
4. Test: two native apps in a call (the web cannot connect media in this
   machine's headless browser), and a web and a native app by hand.
