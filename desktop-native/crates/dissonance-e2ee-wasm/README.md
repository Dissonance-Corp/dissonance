# dissonance-e2ee-wasm

[`dissonance-e2ee`](../dissonance-e2ee) for the web client: the same crate,
compiled to WebAssembly, with a JavaScript API and TypeScript types.
`src/lib.rs` only translates values in and out.

On any target other than `wasm32` this crate is empty, so the app builds and
`cargo test --workspace` pay nothing for it.

The web app has the built package in `frontend/src/e2ee/pkg`, with its
store, worker and client next to it, and uses it in encrypted direct
messages: text, files, safety numbers, the backup, the account key and calls
(steps 6 to 10 of `docs/e2ee.md`).

## What a page gets

| Export | What |
| --- | --- |
| `Engine` | The engine the native app runs (`dissonance_e2ee::engine`): `open`, `deviceId`, `refreshKeyPackages`, `enable`, `check`, `sync`, `ingest`, `send`, `messages`, `message`, `notices`, `signOut`; safety numbers (`safetyNumber`, `verify`, `unverify`, `trust`, `hasAccountKey`); a call's key (`callKey`); the backup (`backupStatus`, `enableBackup`, `newRecoveryKey`, `openBackup`, `disableBackup`, `backUp`). Every call returns a promise, and calls take turns, so a page may make them at any time |
| `Transport` (type) | What the page brings to reach the server: one function, `(method, path, body) => Promise<{ status, body }>`, that makes a request as the signed-in session. Which requests to make, and how to read the answers, is the crate's (`dissonance_e2ee::rest`), the same code the native app uses |
| `Store` (type) | What the page brings to keep things: the device's state, how far it read each conversation, the messages it decrypted. The values it is handed are opaque bytes; it keeps them encrypted and hands them back as they were |
| `sealAttachment`, `openAttachment` | A file of a message: encrypted with a key of its own before the upload, and decrypted after the download |
| `Device`, `inspect` | The layer under the engine, for the interop check below |

A failure rejects with an `Error` whose `code` names it (`Unsupported`,
`NotEncrypted`, `MembersWithoutDevices`, `Store`, `Closed`, …). The shapes
are in the package's `.d.ts`.

## Building the package

Once per machine:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked   # the version in Cargo.lock
```

For the web app, from the repository root:

```sh
node frontend/scripts/build-e2ee.mjs
```

It builds the package into `frontend/src/e2ee/pkg` and records a hash of
the sources next to it. Run it after changing this crate or
`dissonance-e2ee` (or updating their dependencies) and commit the result in
the same pull request: `cargo test -p dissonance-e2ee` and the web app's
tests fail while the package is older than the code. A deploy never builds
it.

By hand, for the checks below, from `desktop-native/`:

```sh
cargo build --profile wasm -p dissonance-e2ee-wasm --target wasm32-unknown-unknown
W=target/wasm32-unknown-unknown/wasm/dissonance_e2ee_wasm.wasm
wasm-bindgen --target web    --out-dir crates/dissonance-e2ee-wasm/pkg-web  $W   # browsers
wasm-bindgen --target nodejs --out-dir crates/dissonance-e2ee-wasm/pkg-node $W   # the test below
```

The `wasm` profile (in `desktop-native/Cargo.toml`) builds for size. The
package is about 1.8 MiB, 510 KiB with brotli. A clean build takes one to
three minutes. `pkg-*` folders are not committed.

## The backup, written twice

`tests/backup.mjs` writes and reads recovery keys, wraps the root key and
seals records with Node's own HKDF and ChaCha20-Poly1305 (and HChaCha20,
written out), from the description in `design/e2ee/backup.json` alone, and
compares byte for byte:

```sh
node crates/dissonance-e2ee-wasm/tests/backup.mjs
```

## The account key, written twice

`tests/account.mjs` derives the account key, signs and checks devices with
Node's own HKDF and Ed25519, and computes a person's safety-number part with
one, from the description in `design/e2ee/account.json` alone, and compares
byte for byte:

```sh
node crates/dissonance-e2ee-wasm/tests/account.mjs
```

## Safety numbers, written twice

`tests/safety.mjs` computes the cases of `design/e2ee/safety.json` with
Node's own SHA-512, from their description alone:

```sh
node crates/dissonance-e2ee-wasm/tests/safety.mjs
```

## The file layout, written twice

`tests/attachment.mjs` seals and opens files with Node's own AES-256-GCM,
from the description in `design/e2ee/attachment.json` and nothing else, and
compares: every case byte for byte, and each side opening what the other
sealed.

```sh
node crates/dissonance-e2ee-wasm/tests/attachment.mjs
```

## The interop check

A native build and a WebAssembly build exchange real messages, device
changes and saved state, in both directions:

```sh
cargo build --release -p dissonance-e2ee --example interop
node crates/dissonance-e2ee-wasm/tests/interop.mjs target/release/examples/interop crates/dissonance-e2ee-wasm/pkg-node
```

## The engine against a real server

The package's `Engine`, in Node, against a running backend: turning
encryption on, messages and edits, an item pushed on the socket, many calls
at once, a new device, safety numbers, a reload, signing out, a reset, the
backup and the account key's signature. The store is in memory and follows
the `Store` contract to the letter, so it is also the reference for the
browser's.

```sh
# backend with REGISTRATION=open; on an empty database the first account
# needs the setup code from the backend log
DISSONANCE_URL=http://localhost:4000 DISSONANCE_SETUP_CODE=<code> \
  node crates/dissonance-e2ee-wasm/tests/engine.mjs
node crates/dissonance-e2ee-wasm/tests/engine.mjs --offline   # the checks that need no backend
```

With `DISSONANCE_NATIVE_PEER` set, a native app joins the same conversation
(its engine, its store and its HTTP client, with no window), and the two
exchange messages, edits and device changes through the server:

```sh
cargo build -p dissonance-core --example e2ee_peer
DISSONANCE_NATIVE_PEER=target/debug/examples/e2ee_peer ... node crates/dissonance-e2ee-wasm/tests/engine.mjs
```

The server takes 10 messages per person every 10 seconds, so that part
waits 10 seconds first.

Neither check is part of CI (they need the WebAssembly toolchain, Node and,
for the second, a backend; CI minutes are limited): run them when either
crate or OpenMLS changes.

On Windows, set `CARGO_TARGET_DIR` to a short folder and use it in place of
`target` (and `interop.exe`).
