# E2EE prototype

**Superseded.** The real crate is
[`crates/dissonance-e2ee`](../../crates/dissonance-e2ee) (and
[`dissonance-e2ee-wasm`](../../crates/dissonance-e2ee-wasm) for the web),
which both apps use, against the real server. It checks identities and has
the last-resort key package, the envelope, files and safety numbers that
this one left out. This folder stays as the record of what the prototype
showed (`docs/e2ee.md` §13); it is not kept up to date.

Step 2 of [`docs/e2ee.md`](../../../docs/e2ee.md): a small crate on
[OpenMLS](https://github.com/openmls/openmls) 0.9.2 that answers the points
the design left "to confirm". **The apps don't use it.** It is its own Cargo
workspace, so it stays out of the app's lockfile, builds and release tests.
The real crate (step 3) starts from what was learned here.

## What is here

| Path | What |
| --- | --- |
| `src/lib.rs` | `Device`: one installed app. Key packages, create/join a group, add, remove, leave, refresh keys, external join, encrypt, process, save and load its state |
| `src/rpc.rs` | The same API as JSON commands. The WebAssembly build exports it; the native `interop` example reads it from stdin |
| `tests/scenarios.rs` | The situations of the design, between devices in one process |
| `examples/measure.rs` | Sizes and times on the native target |
| `examples/interop.rs`, `web/interop.mjs` | A native build and a WebAssembly build exchanging real messages |
| `web/bench.mjs` | Size of the WebAssembly package and times in it (Node) |
| `web/worker-check/` | The WebAssembly build in a Web Worker in Chromium, its state in IndexedDB under a WebCrypto key that cannot be exported, across a browser restart |

## Running it

Needs Rust 1.91 or newer, Node, and once:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked   # same version as in Cargo.lock
```

From this folder:

```sh
cargo test                                    # the scenarios, native
cargo run --release --example measure         # sizes and times, native

# The WebAssembly packages (web/pkg-node, web/pkg-web; not committed)
cargo build --release --target wasm32-unknown-unknown --lib
W=target/wasm32-unknown-unknown/release/dissonance_e2ee_prototype.wasm
wasm-bindgen --target nodejs --out-dir web/pkg-node $W
wasm-bindgen --target web    --out-dir web/pkg-web  $W

cargo build --release --example interop
node web/interop.mjs target/release/examples/interop   # native <-> WebAssembly
node web/bench.mjs                                     # WebAssembly size and times
node web/worker-check/run.mjs                          # Chromium (uses frontend/node_modules/playwright)
```

On Windows, set `CARGO_TARGET_DIR` to a short folder and use that in place of
`target` (and `interop.exe`).

## What it showed

Run on 2026-11-15, Windows 11, Rust 1.100, Node 26, Chromium from Playwright.

### The design holds

- **One crate, two targets.** The same code builds for the native app and for
  `wasm32-unknown-unknown`, and the two builds talk to each other in both
  directions: group made on one side and joined on the other, messages,
  a new device, a removal, and a state saved by one build and loaded by the
  other (`web/interop.mjs`, 8 steps).
- **A member's new device joins by external commit**, with nobody else
  online. It needs the public group information of the current epoch, so the
  server keeps one copy per conversation and whoever commits uploads a new
  one (1.1 KiB for 4 devices, 4.2 KiB for 20). The others see the commit and
  who made it. The new device cannot read anything sent before it joined.
- **The server's two ordering rules are the right ones.** A commit made for
  an epoch that has passed is rejected by every device, so the loser of a
  race drops its commit, applies the winner's and makes a new one. A message
  encrypted in epoch N is unreadable for a device that already applied the
  commit to N+1, so the server must refuse it and the sender must send it
  again.
- **A message decrypts once**, and a device cannot decrypt what it sent
  (OpenMLS reports it as its own). Both confirm that each app needs a local
  store of plaintext.
- **Leaving is a proposal.** A device cannot remove itself; another member
  commits it. A removed device learns it from the commit, and from then on
  can neither read nor write.
- **The web side works as designed:** WebAssembly in a Web Worker, the state
  encrypted with AES-GCM under a key generated as non-extractable
  (`exportKey` is refused), key and ciphertext in IndexedDB, all still there
  and usable after the browser is closed and opened again.

### Numbers

| | Native | WebAssembly (Node) |
| --- | --- | --- |
| New device (signing key) | 0.02 ms | 0.06 ms |
| Key package | 0.11 ms, 282 bytes | 0.29 ms |
| Create a group of 4 devices | 1.1 ms | 12–20 ms |
| Create a group of 20 devices | 4.1 ms | 12 ms |
| Join from a welcome (20 devices) | 1.1 ms | 3.4 ms |
| Encrypt or decrypt a message | 0.05 ms | 0.13–0.19 ms |
| Key refresh commit (20 devices) | 1.1 ms, 2.1 KiB | 4.9 ms |
| External join (20 devices) | 1.6 ms, 836 bytes | 4.9 ms |

(The first WebAssembly calls include the engine warming up, which is why 4
devices can take longer than 20.) In the Chromium worker: 10–17 ms to load
and compile the package, 15 ms to create a group, 0.16 ms per message, 8 ms
to decrypt and load the saved state.

- **WebAssembly package:** 1653 KiB, 526 KiB with gzip, 393 KiB with brotli.
  Small enough to load only when an encrypted conversation is opened. Not
  tried: `wasm-opt`, which usually takes off some more.
- **Messages on the wire:** a welcome for 20 devices is 7 KiB, the commit
  that adds them 6 KiB.
- **Saved state:** 14 KiB for one conversation of 4 devices, 37 KiB for one
  of 20.
- **Padding:** with a step of 256 bytes, every text up to 173 bytes gives the
  same 308-byte ciphertext, and longer ones grow 256 bytes at a time. With
  128 the first step ended at 45 bytes, which a short message inside the JSON
  envelope already passes.

### What changes in the design

1. **No SQLCipher on native.** It needs OpenSSL, and building OpenSSL from
   source needs a full Perl: on this Windows machine the build fails at
   `perl ./Configure` (the Perl that comes with Git lacks modules). It would
   be a new requirement on every build machine and for every contributor,
   and one more C crypto library to follow. Plain SQLite (`rusqlite`,
   `bundled`) builds here in 13 seconds with nothing extra. So: plain SQLite,
   and the app encrypts each value before writing it, with the key from the
   OS keychain.
2. **The state is written entry by entry, not as one blob.** OpenMLS keeps
   its state as a key-value map. The prototype saves the whole map at once,
   which is fine for one conversation and wrong for two hundred: every
   message would rewrite megabytes. The real crate implements OpenMLS's
   storage trait and writes what changed. The trait is synchronous and
   IndexedDB is not, so on the web the map lives in memory and changed
   entries are written behind it, **before** the message they belong to is
   sent.
3. **Who a device says it is must be checked.** The prototype uses MLS basic
   credentials, where a device states its own identity, and accepts any. The
   real crate must check every member's identity and signing key against the
   server's device list whenever a device joins or a commit arrives, and
   surface what it finds (the device notices of §6).

### Build notes for step 3

- Randomness in the browser needs two settings, because the dependency tree
  has two versions of `getrandom`: the `js` feature for 0.2 (RustCrypto) and
  a `--cfg getrandom_backend="wasm_js"` flag for 0.4 (OpenMLS). See
  `Cargo.toml` and `.cargo/config.toml`.
- `wasm-bindgen-cli` must be the same version as the `wasm-bindgen` crate in
  the lockfile.
- OpenMLS asks for Rust 1.91 or newer.

### Not covered

- Checking identities against a device list (item 3 above), key package
  rotation and the last-resort package, the message envelope, attachments,
  safety numbers.
- A real server: the tests carry the bytes themselves.
- Firefox, Safari and the mobile WebView; only Chromium ran. Headless
  Chromium did not grant persistent storage (`navigator.storage.persist()`
  returned false), so the app must cope with the browser clearing its data:
  that install becomes a new device.
- Native builds on Linux and macOS. No problem is expected (the crate
  compiles to WebAssembly without a C compiler, so there is no C code in
  it), but only Windows ran.
