// Safety numbers (docs/e2ee.md §6), written a second time: here with Node's own SHA-512,
// from the description in design/e2ee/safety.json and nothing else. The crate is checked
// against the same cases (dissonance-e2ee/tests/vectors.rs); if both agree with them, the
// description is enough to write another implementation.
//
//   node tests/safety.mjs

import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const vectors = JSON.parse(readFileSync(new URL('../../../../design/e2ee/safety.json', import.meta.url), 'utf8'))

function fingerprint(user, keys) {
  const sorted = [...new Map(keys.map((k) => [k.toString('hex'), k])).values()].sort(Buffer.compare)
  const part = Buffer.concat(sorted.flatMap((key) => [Buffer.from([key.length >> 8, key.length & 0xff]), key]))
  let hash = createHash('sha512').update(Buffer.from([0, 0])).update(part).update(Buffer.from(user, 'utf8')).digest()
  for (let i = 0; i < 5200; i++) hash = createHash('sha512').update(hash).update(part).digest()
  return hash.subarray(0, 30)
}

function digits(print) {
  let out = ''
  for (let i = 0; i < 30; i += 5) {
    const n = print.subarray(i, i + 5).reduce((n, b) => n * 256n + BigInt(b), 0n)
    out += String(n % 100000n).padStart(5, '0')
  }
  return out
}

for (const c of vectors.cases) {
  const person = (side) => [c[side].user, fingerprint(c[side].user, c[side].keys.map((k) => Buffer.from(k, 'base64')))]
  const [[a, fa], [b, fb]] = [person('a'), person('b')]
  assert.equal(digits(fa), c.aDigits, c.name)
  assert.equal(digits(fb), c.bDigits, c.name)
  const [first, second] = a <= b ? [fa, fb] : [fb, fa]
  assert.equal(digits(first) + digits(second), c.digits, c.name)
  assert.equal(Buffer.concat([Buffer.from([0, 0]), first, second]).toString('base64'), c.scannable, c.name)
  console.log(`  ok  ${c.name}`)
}
console.log('safety numbers are what their description says')
