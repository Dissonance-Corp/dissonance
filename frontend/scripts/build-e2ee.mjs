// Builds the end-to-end encryption package the web app runs (src/e2ee/pkg) from the
// shared Rust crate, and records which sources it was built from.
//
//   node frontend/scripts/build-e2ee.mjs
//
// Run it after changing desktop-native/crates/dissonance-e2ee or dissonance-e2ee-wasm
// (or updating their dependencies) and commit the result. It needs the Rust toolchain
// with the wasm32-unknown-unknown target and wasm-bindgen-cli: see
// desktop-native/crates/dissonance-e2ee-wasm/README.md. A deploy never runs this.

import { spawnSync } from 'node:child_process'
import { mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { HASH_FILE, NATIVE, PKG, sourceHash } from './e2ee-source.mjs'

function run(command, args) {
  console.log(`> ${command} ${args.join(' ')}`)
  const result = spawnSync(command, args, { cwd: NATIVE, stdio: 'inherit' })
  if (result.status !== 0) {
    console.error(result.error ? `${command}: ${result.error.message}` : `${command} failed`)
    process.exit(result.status ?? 1)
  }
}

// The compiler writes source paths into the package (for panic messages), and those of this
// machine carry its user's name: they are replaced. Added to the flags of
// desktop-native/.cargo/config.toml (RUSTFLAGS would take their place).
const home = homedir()
const remap = [`--remap-path-prefix=${home}=/home`, `--remap-path-prefix=${NATIVE}=/dissonance`]
run('cargo', [
  '--config', `target.wasm32-unknown-unknown.rustflags=${JSON.stringify(remap)}`,
  'build', '--profile', 'wasm', '-p', 'dissonance-e2ee-wasm', '--target', 'wasm32-unknown-unknown',
])

const target = process.env.CARGO_TARGET_DIR ?? join(NATIVE, 'target')
const wasm = join(target, 'wasm32-unknown-unknown/wasm/dissonance_e2ee_wasm.wasm')
const built = readFileSync(wasm)
if ([home, home.replaceAll('\\', '/')].some((path) => built.includes(path))) {
  console.error(`The package still names ${home}: not replacing the committed one.`)
  process.exit(1)
}
rmSync(PKG, { recursive: true, force: true })
mkdirSync(PKG, { recursive: true })
run('wasm-bindgen', ['--target', 'web', '--out-dir', PKG, wasm])

writeFileSync(HASH_FILE, sourceHash() + '\n')
for (const name of readdirSync(PKG)) {
  console.log(`  ${name}  ${(statSync(join(PKG, name)).size / 1024).toFixed(0)} KiB`)
}
console.log('Commit frontend/src/e2ee/pkg.')
