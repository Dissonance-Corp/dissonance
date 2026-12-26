// The backup's keys and records (docs/e2ee.md §15), written a second time: here with Node's
// own HKDF and ChaCha20-Poly1305 (XChaCha20 is ChaCha20 with a key from HChaCha20, written
// out below), from the description in design/e2ee/backup.json and nothing else. The crate
// is checked against the same cases (dissonance-e2ee/tests/vectors.rs).
//
//   node tests/backup.mjs

import { createCipheriv, createDecipheriv, hkdfSync } from 'node:crypto'
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const vectors = JSON.parse(readFileSync(new URL('../../../../design/e2ee/backup.json', import.meta.url), 'utf8'))
const raw = (text) => Buffer.from(text, 'base64')
const step = (text) => console.log(`  ok  ${text}`)

// -- Crockford's base32 ----------------------------------------------------------------------

const ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'

function write(bytes) {
  let bits = ''
  for (const byte of bytes) bits += byte.toString(2).padStart(8, '0')
  bits = bits.padEnd(260, '0')
  let text = ''
  for (let i = 0; i < 260; i += 5) text += ALPHABET[parseInt(bits.slice(i, i + 5), 2)]
  return text.match(/.{4}/g).join(' ')
}

function read(text) {
  const clean = text.replace(/[\s-]/g, '').toUpperCase().replace(/[IL]/g, '1').replace(/O/g, '0')
  assert.equal(clean.length, 52)
  const bits = [...clean].map((c) => ALPHABET.indexOf(c).toString(2).padStart(5, '0')).join('')
  assert.equal(bits.slice(256), '0000')
  return Buffer.from(bits.slice(0, 256).match(/.{8}/g).map((b) => parseInt(b, 2)))
}

// -- XChaCha20-Poly1305 -------------------------------------------------------------------------

function hchacha20(key, nonce16) {
  const rotl = (v, n) => ((v << n) | (v >>> (32 - n))) >>> 0
  const s = new Uint32Array(16)
  s.set([0x61707865, 0x3320646e, 0x79622d32, 0x6b206574])
  for (let i = 0; i < 8; i++) s[4 + i] = key.readUInt32LE(i * 4)
  for (let i = 0; i < 4; i++) s[12 + i] = nonce16.readUInt32LE(i * 4)
  const quarter = (a, b, c, d) => {
    s[a] = (s[a] + s[b]) >>> 0; s[d] = rotl(s[d] ^ s[a], 16)
    s[c] = (s[c] + s[d]) >>> 0; s[b] = rotl(s[b] ^ s[c], 12)
    s[a] = (s[a] + s[b]) >>> 0; s[d] = rotl(s[d] ^ s[a], 8)
    s[c] = (s[c] + s[d]) >>> 0; s[b] = rotl(s[b] ^ s[c], 7)
  }
  for (let i = 0; i < 10; i++) {
    quarter(0, 4, 8, 12); quarter(1, 5, 9, 13); quarter(2, 6, 10, 14); quarter(3, 7, 11, 15)
    quarter(0, 5, 10, 15); quarter(1, 6, 11, 12); quarter(2, 7, 8, 13); quarter(3, 4, 9, 14)
  }
  const out = Buffer.alloc(32)
  ;[0, 1, 2, 3, 12, 13, 14, 15].forEach((w, i) => out.writeUInt32LE(s[w], i * 4))
  return out
}

function xchacha(key, nonce24) {
  return { key: hchacha20(key, nonce24.subarray(0, 16)), nonce: Buffer.concat([Buffer.alloc(4), nonce24.subarray(16)]) }
}

function seal(key, nonce24, aad, plain) {
  const x = xchacha(key, nonce24)
  const cipher = createCipheriv('chacha20-poly1305', x.key, x.nonce, { authTagLength: 16 })
  cipher.setAAD(aad, { plaintextLength: plain.length })
  return Buffer.concat([Buffer.from([1]), nonce24, cipher.update(plain), cipher.final(), cipher.getAuthTag()])
}

function open(key, aad, sealed) {
  if (sealed[0] !== 1) throw new Error('another version')
  const nonce24 = sealed.subarray(1, 25)
  const body = sealed.subarray(25, sealed.length - 16)
  const x = xchacha(key, nonce24)
  const decipher = createDecipheriv('chacha20-poly1305', x.key, x.nonce, { authTagLength: 16 })
  decipher.setAAD(aad, { plaintextLength: body.length })
  decipher.setAuthTag(sealed.subarray(sealed.length - 16))
  return Buffer.concat([decipher.update(body), decipher.final()])
}

const derive = (ikm, info) => Buffer.from(hkdfSync('sha256', ikm, Buffer.from('dissonance-e2ee backup v1'), Buffer.from(info), 32))
const rootAad = (user) => Buffer.concat([Buffer.from('dissonance-e2ee backup root\0'), Buffer.from(user)])
const recordAad = (id) => Buffer.concat([Buffer.from('dissonance-e2ee backup record\0'), Buffer.from(id)])

function padded(content) {
  const length = Math.ceil((content.length + 4) / 256) * 256
  const out = Buffer.alloc(length)
  out.writeUInt32BE(content.length, 0)
  content.copy(out, 4)
  return out
}

// -- the cases -------------------------------------------------------------------------------

for (const c of vectors.recoveryKeys) {
  assert.equal(write(raw(c.bytes)), c.text)
  assert.deepEqual(read(c.text.toLowerCase().replace(/ /g, '-')), raw(c.bytes))
}
step(`${vectors.recoveryKeys.length} recovery keys are written and read as the description says`)

const w = vectors.wrapped
const recovery = read(w.recoveryKey)
assert.deepEqual(seal(derive(recovery, 'wrap'), raw(w.nonce), rootAad(w.user), raw(w.root)), raw(w.wrapped))
assert.deepEqual(open(derive(recovery, 'wrap'), rootAad(w.user), raw(w.wrapped)), raw(w.root))
step('the root key is wrapped byte for byte as the crate wraps it')

const recordKey = derive(raw(vectors.root), 'records')
for (const c of vectors.records) {
  assert.deepEqual(seal(recordKey, raw(vectors.nonce), recordAad(c.id), padded(raw(c.content))), raw(c.sealed), c.id)
}
step(`${vectors.records.length} records are sealed byte for byte as the crate seals them`)

for (const c of vectors.refused) {
  const attempt = () =>
    c.kind === 'wrapped' ? open(derive(recovery, 'wrap'), rootAad(c.user), raw(c.data)) : open(recordKey, recordAad(c.id), raw(c.data))
  assert.throws(attempt, undefined, c.name)
}
step(`${vectors.refused.length} things that must not open do not open`)
console.log('the backup is what its description says')
