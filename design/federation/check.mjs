// A second implementation of the federation protocol's signatures (docs/federation-protocol.md),
// in Node's own crypto, checked against the cases: node design/federation/check.mjs
// It shares no code with the backend, so the two agreeing means the cases say what the
// specification says.
import { createHash, createPrivateKey, createPublicKey, sign, verify } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'

const here = dirname(fileURLToPath(import.meta.url))
const read = (name) => JSON.parse(readFileSync(join(here, name), 'utf8'))
const b64u = (buf) => Buffer.from(buf).toString('base64url')

// An Ed25519 key from its 32-byte seed (PKCS#8 around it).
function keyOf(k) {
  const der = Buffer.concat([Buffer.from('302e020100300506032b657004220420', 'hex'), Buffer.from(k.seed, 'hex')])
  const privateKey = createPrivateKey({ key: der, format: 'der', type: 'pkcs8' })
  const raw = createPublicKey(privateKey).export({ format: 'der', type: 'spki' }).subarray(-32)
  assert.equal(b64u(raw), k.publicKey, `public key of ${k.name}`)
  assert.equal(b64u(createHash('sha256').update(raw).digest()).slice(0, 12), k.keyId, `key id of ${k.name}`)
  return { ...k, privateKey, publicKey: createPublicKey(privateKey), raw }
}

const COMPONENTS = '("@method" "@target-uri" "content-digest")'
const digestOf = (body) => `sha-256=:${createHash('sha256').update(body ?? '').digest('base64')}:`
const paramsOf = (created, nonce, keyid) => `${COMPONENTS};created=${created};nonce="${nonce}";keyid="${keyid}";alg="ed25519"`
const baseOf = (method, url, digest, params) =>
  [`"@method": ${method}`, `"@target-uri": ${url}`, `"content-digest": ${digest}`, `"@signature-params": ${params}`].join('\n')

// The receiving side, as section 4 says: the reason a request is refused, or null.
function check(req, keys) {
  const input = req.signatureInput
  if (!input.startsWith('sig1=')) return 'bad_signature_input'
  const params = input.slice(5)
  if (!params.startsWith(COMPONENTS + ';')) return 'bad_signature_input'
  const fields = Object.fromEntries(params.slice(COMPONENTS.length + 1).split(';').map((p) => p.split(/=(.*)/s).slice(0, 2)))
  if (Object.keys(fields).sort().join() !== 'alg,created,keyid,nonce' || fields.alg !== '"ed25519"') return 'bad_signature_input'
  const [domain, keyId] = fields.keyid.replace(/"/g, '').split('#')
  const key = keys.find((k) => k.domain === domain && k.keyId === keyId)
  if (req.contentDigest !== digestOf(req.body)) return 'digest_mismatch'
  const created = Number(fields.created)
  if (created > req.now + 60) return 'from_the_future'
  if (created < req.now - 300) return 'expired'
  const m = /^sig1=:(.*):$/.exec(req.signature)
  if (!m) return 'bad_signature'
  const base = baseOf(req.method.toUpperCase(), req.url, req.contentDigest, params)
  return verify(null, Buffer.from(base), key.publicKey, Buffer.from(m[1], 'base64')) ? null : 'bad_signature'
}

const sig = read('signature.json')
const keys = sig.keys.map(keyOf)
const byName = Object.fromEntries(keys.map((k) => [k.name, k]))

for (const r of sig.requests) {
  const k = byName[r.key]
  const digest = digestOf(r.body)
  const params = paramsOf(r.created, r.nonce, `${k.domain}#${k.keyId}`)
  const base = baseOf(r.method, r.url, digest, params)
  assert.equal(digest, r.contentDigest, `${r.name}: digest`)
  assert.equal(`sig1=${params}`, r.signatureInput, `${r.name}: Signature-Input`)
  assert.equal(base, r.signatureBase, `${r.name}: signature base`)
  assert.equal(`sig1=:${sign(null, Buffer.from(base), k.privateKey).toString('base64')}:`, r.signature, `${r.name}: Signature`)
  assert.equal(check({ ...r, now: r.created }, keys), null, `${r.name}: accepted`)
}

for (const r of sig.refused) assert.equal(check(r, keys), r.reason, `refused: ${r.name}`)

const rot = sig.rotation
const domain = Buffer.from(rot.domain)
const length = Buffer.alloc(2)
length.writeUInt16BE(domain.length)
const message = Buffer.concat([Buffer.from('dissonance-federation key v1'), Buffer.from([0]), length, domain, byName[rot.newKey].raw])
assert.equal(message.toString('hex'), rot.message, 'rotation message')
assert.ok(verify(null, message, byName[rot.oldKey].publicKey, Buffer.from(rot.signature, 'base64url')), 'rotation signature')

const tok = read('identity-token.json')
const [h, c, s] = tok.token.split('.')
assert.deepEqual(JSON.parse(Buffer.from(h, 'base64url')), tok.header, 'token header')
assert.deepEqual(JSON.parse(Buffer.from(c, 'base64url')), tok.claims, 'token claims')
assert.ok(verify(null, Buffer.from(`${h}.${c}`), byName[tok.key].publicKey, Buffer.from(s, 'base64url')), 'token signature')

// The claims a visited instance (b.example) checks, section 6.
function claimsReason(claims, now) {
  if (claims.use !== 'guest') return 'invalid'
  if (claims.aud !== 'b.example') return 'wrong_audience'
  if (claims.exp <= now) return 'expired'
  if (claims.iat > now + 60) return 'from_the_future'
  if (claims.exp - claims.iat > 300) return 'invalid'
  return null
}
assert.equal(claimsReason(tok.claims, tok.now), null, 'token accepted')
for (const r of tok.refused) assert.equal(claimsReason({ ...tok.claims, ...r.changes }, tok.now), r.reason, `token refused: ${r.name}`)

// A device list signed by the person's home, section 8.4.
const dl = read('device-list.json')
const LIST_LABEL = Buffer.concat([Buffer.from('dissonance-federation devices v1'), Buffer.from([0])])
function listReason(signed, now) {
  const key = keys.find((k) => k.domain === dl.domain && k.keyId === signed.key)
  if (!key) return 'unknown_key'
  const bytes = Buffer.from(signed.list, 'base64url')
  const message = Buffer.concat([LIST_LABEL, bytes])
  if (!verify(null, message, key.publicKey, Buffer.from(signed.signature, 'base64url'))) return 'bad_signature'
  const list = JSON.parse(bytes)
  if (list.v !== 1 || list.domain !== dl.domain || list.user !== dl.user || !Number.isInteger(list.at)) return 'invalid'
  if (!(list.at > now - 86400 && list.at <= now + 60)) return 'stale'
  return Array.isArray(list.devices) ? null : 'invalid'
}
const dlBytes = Buffer.from(dl.signed.list, 'base64url')
assert.deepEqual(JSON.parse(dlBytes), dl.list, 'device list')
assert.equal(Buffer.concat([LIST_LABEL, dlBytes]).toString('hex'), dl.message, 'device list message')
assert.equal(listReason(dl.signed, dl.now), null, 'device list accepted')
for (const r of dl.refused) assert.equal(listReason(r.signed, r.now), r.reason, `device list refused: ${r.name}`)

// Who added whom to a group, signed by the adder's home, section 8.7.
const ga = read('group-add.json')
const ADD_LABEL = Buffer.concat([Buffer.from('dissonance-federation group add v1'), Buffer.from([0])])
function addReason(signed, now) {
  const key = keys.find((k) => k.domain === ga.domain && k.keyId === signed.key)
  if (!key) return 'unknown_key'
  const bytes = Buffer.from(signed.add, 'base64url')
  const message = Buffer.concat([ADD_LABEL, bytes])
  if (!verify(null, message, key.publicKey, Buffer.from(signed.signature, 'base64url'))) return 'bad_signature'
  const add = JSON.parse(bytes)
  if (add.v !== 1 || add.domain !== ga.domain || add.by !== ga.by || add.conversation !== ga.conversation) return 'invalid'
  if (!Number.isInteger(add.at) || !Array.isArray(add.users)) return 'invalid'
  if (!(add.at > now - (7 * 86400 + 3600) && add.at <= now + 60)) return 'stale'
  return null
}
const gaBytes = Buffer.from(ga.signed.add, 'base64url')
assert.deepEqual(JSON.parse(gaBytes), ga.add, 'group add')
assert.equal(Buffer.concat([ADD_LABEL, gaBytes]).toString('hex'), ga.message, 'group add message')
assert.equal(addReason(ga.signed, ga.now), null, 'group add accepted')
for (const r of ga.refused) assert.equal(addReason(r.signed, r.now), r.reason, `group add refused: ${r.name}`)

console.log(
  `ok: ${sig.requests.length} requests, ${sig.refused.length} refusals, the rotation, the identity token, the device list and ${dl.refused.length} refused lists, the group add and ${ga.refused.length} refused ones`,
)
