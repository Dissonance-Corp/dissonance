// The sources the end-to-end encryption package (src/e2ee/pkg) is built from, and their
// hash. The package is committed, not built on deploy, so this hash is how anyone can
// tell that it matches the code: build-e2ee.mjs writes it next to the package, and a
// test here (src/e2ee/pkg.test.ts) and one in the crate (dissonance-e2ee/tests/package.rs)
// compare it with the sources.

import { createHash } from 'node:crypto'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
export const NATIVE = join(REPO, 'desktop-native')
export const PKG = join(REPO, 'frontend/src/e2ee/pkg')
export const HASH_FILE = join(PKG, 'source-hash.txt')

/** The crates whose code ends up in the package. */
const CRATES = ['crates/dissonance-e2ee', 'crates/dissonance-e2ee-wasm']

function rustFiles(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) return rustFiles(path)
    return name.endsWith('.rs') ? [path] : []
  })
}

/** Paths relative to desktop-native/, with forward slashes, sorted. */
export function sourceFiles() {
  const files = CRATES.flatMap((crate) => [join(NATIVE, crate, 'Cargo.toml'), ...rustFiles(join(NATIVE, crate, 'src'))])
  return files.map((path) => path.slice(NATIVE.length + 1).replaceAll('\\', '/')).sort()
}

/**
 * SHA-256, in hex, over each file's path and content (line endings as LF), each followed
 * by a zero byte. dissonance-e2ee/tests/package.rs computes the same.
 */
export function sourceHash() {
  const hash = createHash('sha256')
  for (const file of sourceFiles()) {
    const content = readFileSync(join(NATIVE, file), 'utf8').replaceAll('\r\n', '\n')
    hash.update(file).update('\0').update(content).update('\0')
  }
  return hash.digest('hex')
}
