// The account key (docs/e2ee.md §15), written a second time: here with Node's own HKDF,
// Ed25519 and SHA-512, from the description in design/e2ee/account.json and nothing else.
// The crate is checked against the same cases (dissonance-e2ee/tests/vectors.rs).
//
//   node tests/account.mjs

import { createHash, createPrivateKey, createPublicKey, hkdfSync, sign, verify } from 'node:crypto'
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const vectors = JSON.parse(readFileSync(new URL('../../../../design/e2ee/account.json', import.meta.url), 'utf8'))
const raw = (text) => Buffer.from(text, 'base64')
const step = (text) => console.log(`  ok  ${text}`)

// -- the key ---------------------------------------------------------------------------------

const seed = Buffer.from(hkdfSync('sha256', raw(vectors.root), Buffer.from('dissonance-e2ee backup v1'), Buffer.from('account'), 32))
// An Ed25519 private key from its 32-byte seed: PKCS #8 is a fixed prefix and the seed.
const privateKey = createPrivateKey({ key: Buffer.concat([Buffer.from('302e020100300506032b657004220420', 'hex'), seed]), format: 'der', type: 'pkcs8' })
const publicOf = (key) => createPublicKey(key).export({ format: 'der', type: 'spki' }).subarray(-32)
assert.deepEqual(publicOf(privateKey), raw(vectors.public))
step('the account key from the root key')

// -- devices -----------------------------------------------------------------------------------

const length = (bytes) => {
  const out = Buffer.alloc(2)
  out.writeUInt16BE(bytes.length)
  return out
}
const statement = (user, device, signingKey) =>
  Buffer.concat([Buffer.from('dissonance-e2ee device v1\0'), ...[Buffer.from(user), Buffer.from(device), signingKey].flatMap((p) => [length(p), p])])
// A public key from its 32 bytes: SPKI is a fixed prefix and the key.
const publicKey = (bytes) => createPublicKey({ key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), bytes]), format: 'der', type: 'spki' })
const checks = (c) => verify(null, statement(c.user, c.device, raw(c.signingKey)), publicKey(raw(c.public ?? vectors.public)), raw(c.signature))

for (const c of vectors.devices) {
  assert.deepEqual(statement(c.user, c.device, raw(c.signingKey)), raw(c.statement), c.device)
  // Ed25519 signatures are deterministic: the same, byte for byte.
  assert.deepEqual(sign(null, raw(c.statement), privateKey), raw(c.signature), c.device)
  assert.ok(checks(c), c.device)
}
step('devices signed by the account key, byte for byte')
for (const c of vectors.refused) assert.ok(!checks(c), c.name)
step('signatures moved to another device, account or key, or changed, do not check')

// -- the safety number ---------------------------------------------------------------------------

function fingerprintDigits(version, user, keys) {
  const sorted = [...keys].sort(Buffer.compare)
  const part = Buffer.concat(sorted.flatMap((k) => [length(k), k]))
  const v = Buffer.alloc(2)
  v.writeUInt16BE(version)
  let hash = createHash('sha512').update(v).update(part).update(Buffer.from(user)).digest()
  for (let i = 0; i < 5200; i++) hash = createHash('sha512').update(hash).update(part).digest()
  let digits = ''
  for (let i = 0; i < 30; i += 5) digits += String(Number(hash.readUIntBE(i, 5) % 100000)).padStart(5, '0')
  return digits
}
const f = vectors.fingerprint
assert.equal(fingerprintDigits(1, f.user, [raw(f.public)]), f.digits)
assert.notEqual(fingerprintDigits(0, f.user, [raw(f.public)]), f.digits)
step("a person's safety-number part with an account key (version 1)")

console.log('the account key is what its description says')
