// The layout of an encrypted file (docs/e2ee.md §7), written a second time: here with
// Node's own AES-256-GCM, from the description in design/e2ee/attachment.json and nothing
// else. If this and the crate agree on every case, and each opens what the other sealed,
// the layout is what the description says and another implementation can be written
// from it.
//
//   node tests/attachment.mjs [<folder of the wasm-bindgen package>]
//
// How to build the package: ../README.md.

import { createCipheriv, createDecipheriv, createHash, randomBytes } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
import assert from 'node:assert/strict'

const pkgDir = process.argv[2] ?? new URL('../pkg-node', import.meta.url).pathname
const { sealAttachment, openAttachment } = createRequire(import.meta.url)(resolve(pkgDir, 'dissonance_e2ee_wasm.js'))
const vectors = JSON.parse(readFileSync(new URL('../../../../design/e2ee/attachment.json', import.meta.url), 'utf8'))

const PIECE = 65536
const TAG = 16
const raw = (text) => Buffer.from(text, 'base64')
const sha256 = (bytes) => createHash('sha256').update(bytes).digest()
const step = (text) => console.log(`  ok  ${text}`)

/** The nonce of piece `index`: the 7 random bytes, the index, and whether it is the last. */
function nonce(random, index, last) {
  const out = Buffer.alloc(12)
  Buffer.from(random).copy(out)
  out.writeUInt32BE(index, 7)
  out[11] = last ? 1 : 0
  return out
}

function seal(file, key, random) {
  const header = Buffer.concat([Buffer.from([1]), random])
  const out = [header]
  const pieces = Math.max(1, Math.ceil(file.length / PIECE))
  for (let i = 0; i < pieces; i++) {
    const cipher = createCipheriv('aes-256-gcm', key, nonce(random, i, i === pieces - 1))
    cipher.setAAD(header)
    out.push(cipher.update(file.subarray(i * PIECE, (i + 1) * PIECE)), cipher.final(), cipher.getAuthTag())
  }
  return Buffer.concat(out)
}

function open(sealed, key, hash) {
  if (!sha256(sealed).equals(Buffer.from(hash))) throw new Error('not the file the message refers to')
  const header = sealed.subarray(0, 8)
  const body = sealed.subarray(8)
  if (header.length < 8 || header[0] !== 1 || body.length < TAG) throw new Error('not this layout')
  const out = []
  const pieces = Math.ceil(body.length / (PIECE + TAG))
  for (let i = 0; i < pieces; i++) {
    const piece = body.subarray(i * (PIECE + TAG), (i + 1) * (PIECE + TAG))
    if (piece.length < TAG) throw new Error('a piece without its tag')
    const decipher = createDecipheriv('aes-256-gcm', key, nonce(header.subarray(1), i, i === pieces - 1))
    decipher.setAAD(header)
    decipher.setAuthTag(piece.subarray(piece.length - TAG))
    out.push(decipher.update(piece.subarray(0, piece.length - TAG)), decipher.final())
  }
  return Buffer.concat(out)
}

const pattern = (length) => Buffer.from(Uint8Array.from({ length }, (_, i) => i % 251))

// -- the cases -------------------------------------------------------------------------------

for (const c of vectors.opens) {
  const [key, random] = [raw(c.key), raw(c.random)]
  const file = c.fileLength === undefined ? raw(c.file) : pattern(c.fileLength)
  const sealed = seal(file, key, random)
  if (c.sealed !== undefined) assert.deepEqual(sealed, raw(c.sealed), c.name)
  else {
    assert.equal(sealed.length, c.sealedLength, c.name)
    assert.deepEqual(sha256(sealed), raw(c.sealedSha256), c.name)
  }
  assert.deepEqual(open(sealed, key, sha256(sealed)), file, c.name)
  // And the crate opens what this sealed.
  assert.deepEqual(Buffer.from(openAttachment(sealed, key, sha256(sealed))), file, c.name)
}
step(`${vectors.opens.length} files sealed here are, byte for byte, what the cases say, and the crate opens them`)

for (const c of vectors.refused) {
  const [sealed, key, hash] = [raw(c.sealed), raw(c.key), raw(c.sha256)]
  assert.throws(() => open(sealed, key, hash), undefined, `${c.name} (here)`)
  assert.throws(() => openAttachment(sealed, key, hash), (e) => e.code === 'Unreadable', `${c.name} (crate)`)
}
step(`${vectors.refused.length} files that are not what was uploaded are refused by both`)

// -- each opens what the other sealed, with keys nobody chose ----------------------------------

for (const length of [0, 1, 4096, PIECE - 1, PIECE, PIECE + 1, 5 * PIECE + 123]) {
  const file = randomBytes(length)
  const fromCrate = sealAttachment(file)
  assert.equal(fromCrate.bytes.length, 8 + length + Math.max(1, Math.ceil(length / PIECE)) * TAG)
  assert.deepEqual(Buffer.from(fromCrate.sha256), sha256(fromCrate.bytes))
  assert.deepEqual(open(Buffer.from(fromCrate.bytes), Buffer.from(fromCrate.key), fromCrate.sha256), file, `${length} bytes, sealed by the crate`)

  const [key, random] = [randomBytes(32), randomBytes(7)]
  const fromHere = seal(file, key, random)
  assert.deepEqual(Buffer.from(openAttachment(fromHere, key, sha256(fromHere))), file, `${length} bytes, sealed here`)
}
const [first, second] = [sealAttachment(Buffer.from('same file')), sealAttachment(Buffer.from('same file'))]
assert.notDeepEqual(first.key, second.key)
assert.notDeepEqual(first.bytes, second.bytes)
step('files of 0 bytes to 5 pieces: each side opens what the other sealed; every file gets its own key')

assert.throws(() => openAttachment(first.bytes, first.key.subarray(1), first.sha256), TypeError)
assert.throws(() => openAttachment(first.bytes, first.key, first.sha256.subarray(1)), TypeError)

// A file as large as an upload may be, for the time it takes.
const big = pattern(25 * 1024 * 1024)
const started = performance.now()
const sealed = sealAttachment(big)
const sealing = performance.now() - started
const opened = openAttachment(sealed.bytes, sealed.key, sealed.sha256)
const opening = performance.now() - started - sealing
assert.equal(Buffer.compare(Buffer.from(opened), big), 0)
step(`25 MiB: sealed in ${sealing.toFixed(0)} ms, opened in ${opening.toFixed(0)} ms (WebAssembly)`)

console.log('the layout is what its description says')
