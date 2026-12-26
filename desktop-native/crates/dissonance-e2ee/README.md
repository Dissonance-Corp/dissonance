# dissonance-e2ee

End-to-end encrypted conversations for every Dissonance client. The design is
in [`docs/e2ee.md`](../../../docs/e2ee.md); this crate is its step 3, the part
that is the same on the native app and on the web.

- The **native app** links it.
- The **web app** (and with it Electron and mobile) runs the same code as
  WebAssembly, through [`dissonance-e2ee-wasm`](../dissonance-e2ee-wasm).

One implementation, so the clients cannot disagree. Protocol and primitives
are [OpenMLS](https://github.com/openmls/openmls)'s (MLS, RFC 9420); nothing
cryptographic is ours.

Both apps use it: the native app (step 5) and the web app (step 6), for
text, files, safety numbers, the backup, the account key and calls in
encrypted conversations (steps 7 to 10).

## What it does

| Type | What |
| --- | --- |
| `Device` | One installed app of one person. Publishes key packages; creates and joins the MLS group of each encrypted conversation; adds, removes, leaves, refreshes keys; encrypts and processes messages; exports a secret of the group (a call's key) |
| `Envelope` | What is inside an encrypted message: text and files, or an edit. Version 1 |
| `account` | A person's account key: derived from the backup's root key, it signs each of their devices; their safety-number part when they have one |
| `backup` | A person's backup: the recovery key they write down, the root key it wraps, and the records the root key seals |
| `safety` | Safety numbers: what two people compare to know their apps encrypt for each other's real devices. The engine's `safety_number`, `verify`, `trust` use it |
| `attachment` | A file of a message: `seal` encrypts it with a key of its own before it is uploaded, `open` decrypts a download and refuses anything that is not what was uploaded |
| `Identity`, `Directory`, `Review` | Who a device is (`user/device`, or `user@domain/device` for someone of another instance), the server's device list, and a group compared with it: who should not be there, who is missing |
| `Changes` | The entries of the device's state that changed, for the app to save |
| `engine::Engine` | A device at work: joins its conversations' groups, reads each conversation's sequence in order, sends, and looks after the groups; signs the device with the account key; gives the key of a call in an encrypted conversation (`call_key`, `docs/e2ee.md` §16). The same on every client |
| `engine::Server`, `engine::Store` | What each client brings to the engine: how it reaches the server, and where it keeps the device's state and the messages it decrypted |
| `rest::Rest`, `rest::Transport` | The server's API (`docs/e2ee.md` §14) as an `engine::Server`, spoken once for every client: a client brings only how it makes a request |
| `Error` | What went wrong, in the terms an app acts on (`WrongEpoch`, `NotAMember`, `ProposalsPending`, …) |

It does no network, no disk and no UI. It never logs. Errors never hold
message content or keys.

## Rules for the app that uses it

An app that uses `engine::Engine` gets these from it: the engine saves before
it sends, reads in order, settles its own messages and commits when they come
back, and compares each group with the server's device list. The app's part
is rule 2, and showing what the engine hands back. An app that used `Device`
directly would have to follow all of them.

1. **Save before sending.** After any call, `take_changes()` returns the
   entries that changed. Write them, then send what the call produced. A
   device that sends, crashes and comes back with an older state would
   encrypt its next message with a key it already used.
2. **Encrypt what you save.** The entries hold private keys. The native app
   encrypts each value with a key from the OS keychain; the web app with a
   WebCrypto key that cannot be exported.
3. **Read the server's sequence in order, and skip nothing.** A message or a
   commit from another epoch is refused (`WrongEpoch`): the keys of a past
   epoch are deleted, which is what forward secrecy means.
4. **A commit is pending until the server relays it back.** It is sent with
   the group information it comes with (`Commit::group_info`), and applied
   (`confirm_commit`) only when it arrives in the sequence, after everything
   numbered before it: a device that applied its own commit at once could no
   longer read a message that reached the server just ahead of it. Another
   commit won the epoch: `discard_commit`, process the winner's, and commit
   again if still needed.
5. **Review the group against the server's device list** (`review`) after
   joining and after every commit. A device that is `NotListed` was revoked:
   remove it. `KeyMismatch` and `NotInConversation` never happen honestly:
   remove and warn. `missing` devices have not joined yet.
6. **Commit a request to leave before writing.** While someone's request to
   leave is not committed, `encrypt` answers `ProposalsPending`.
7. **Keep the text.** A message decrypts once, and a device cannot decrypt
   what it sent (`Incoming::Own`). The app's local store is the only copy.
8. **Replace key packages before they expire.** They are valid for 84 days,
   the last-resort one included.

## Checks the crate makes

- A device is added only if the server's device list has it, with the same
  signing key (`add`).
- Every member's credential must be a valid `user/device`, or
  `user@domain/device` for someone whose home is another instance than the
  conversation's (`docs/federation.md` 9.3). A group or a commit with
  anything else is refused, the same way by every app.
- In `engine::Engine`, a device of someone who has an account key counts
  only with that key's signature: one without it is removed with a warning,
  and a device that is not signed yet does not join its conversations
  (`NotSigned`).
- Who has an account key is the server's word, so the engine remembers the
  key it saw for each person: when the list later shows another one, or
  none, everyone in the conversation is told (`AccountKeyChanged`). It
  does not keep a device out for that; `docs/e2ee.md`, section 15, says
  why and what is missing.
- After a commit changes a group, the engine sends nothing to it until it
  has looked at who is in it (`catch_up`); a review that fails is tried
  again before the next message, not ten minutes later.
- The envelope's rules hold for what is sent and for what is received: 4000
  characters of text, 10 files, and a file's address must be an upload of
  this server (`/uploads/…`), so a message cannot make a reader's app fetch
  some other address. The server made these checks when it could read the
  message.

## Tests

```sh
cargo test -p dissonance-e2ee
```

- `src/*`: identities and the review, the envelope, change tracking, files,
  safety numbers, the backup, the account key, and the server's API (which
  request each call is, and how its answer is read).
- `tests/scenarios.rs`: the situations of the design between devices in one
  process (two devices each, a new device, a removal, leaving, two commits in
  one epoch, the server's order, key packages, the device list, saving and
  restarting).
- `tests/engine.rs`: the engine against a server and a store that live in
  memory (turning encryption on, talking, a new device, restarting, signing
  out, a device the server stops listing, one that should not be there, a
  reset, items arriving out of order, files, safety numbers, the backup, the
  account key, one that changes or goes, a group not looked at yet, call
  keys, someone of another instance). The same flows run
  against the real server in `dissonance-core/tests/e2ee_messages_e2e.rs`.
- `tests/vectors.rs`: the cases in [`design/e2ee/`](../../../design/e2ee)
  (`envelope.json`, `attachment.json`, `safety.json`, `backup.json`,
  `account.json`, `identity.json`), which fix the formats for any other
  implementation. `examples/*_vectors.rs` wrote the attachment, safety,
  backup and account files.
- `tests/package.rs`: the web's committed package
  (`frontend/src/e2ee/pkg`) was built from the code here; see
  [`dissonance-e2ee-wasm`](../dissonance-e2ee-wasm/README.md).

The check that a native build and a WebAssembly build understand each other
is in [`dissonance-e2ee-wasm`](../dissonance-e2ee-wasm/README.md).

## Not here yet

- Replacing key packages before they expire (rule 8): the engine tops them
  up as they are used (`refresh_key_packages`), but does not yet replace the
  ones that are about to expire (`docs/e2ee.md` §13).

A device that lost its place in a group (it was removed, or its state fell
behind) calls `forget_group` and `join_external`: it comes back from outside
and its old entry leaves in the same commit.
