// A native build and a WebAssembly build of dissonance-e2ee, talking to each other.
// This script plays the server: it carries the bytes from one side to the other.
//
//   node tests/interop.mjs <native interop example> [<folder of the wasm-bindgen package>]
//
// How to build both sides: ../README.md.

import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
import assert from 'node:assert/strict'

const [nativePath, pkgDir = new URL('../pkg-node', import.meta.url).pathname] = process.argv.slice(2)
if (!nativePath) {
  console.error('usage: node tests/interop.mjs <native interop example> [<wasm package folder>]')
  process.exit(2)
}
const { Device, inspect } = createRequire(import.meta.url)(resolve(pkgDir, 'dissonance_e2ee_wasm.js'))

// -- the native side: JSON lines over stdio -----------------------------------------------

const child = spawn(nativePath, { stdio: ['pipe', 'pipe', 'inherit'] })
const waiting = []
createInterface({ input: child.stdout }).on('line', (line) => waiting.shift()?.(line))

const native = (command) =>
  new Promise((done, fail) => {
    waiting.push((line) => {
      const answer = JSON.parse(line)
      'error' in answer ? fail(new Error(`${command.op} (${command.name}): ${answer.error}`)) : done(answer.ok)
    })
    child.stdin.write(JSON.stringify(command) + '\n')
  })

const b64 = (bytes) => Buffer.from(bytes).toString('base64')
const raw = (text) => new Uint8Array(Buffer.from(text, 'base64'))
const step = (text) => console.log(`  ok  ${text}`)
const who = (identity) => `${identity.user}/${identity.device}`

/** What the web app would keep in IndexedDB: applies what takeChanges() hands out. */
class Disk {
  entries = new Map()
  save(device) {
    const changes = device.takeChanges()
    for (const [key, value] of changes.put) this.entries.set(b64(key), value)
    for (const key of changes.delete) this.entries.delete(b64(key))
    return changes.put.length + changes.delete.length
  }
  list() {
    return [...this.entries].map(([key, value]) => [raw(key), value])
  }
}

async function main() {
  const CONV = '3f0c9a1e-7b2d-4e5f-8a90-1b2c3d4e5f60:0'
  const USERS = ['ana', 'bruno']

  // Ana on the native app, Bruno on the web. The directory is the server's device list.
  const anaPc = await native({ op: 'create', name: 'ana-pc', user: 'ana', device: 'pc' })
  const brunoWeb = Device.create('bruno', 'web')
  const brunoDisk = new Disk()
  const directory = [
    { user: 'ana', device: 'pc', signatureKey: raw(anaPc.signatureKey) },
    { user: 'bruno', device: 'web', signatureKey: brunoWeb.signatureKey() },
  ]
  const forNative = (list) => list.map((d) => ({ ...d, signatureKey: b64(d.signatureKey) }))

  // Native creates the conversation and adds the web device.
  await native({ op: 'create_group', name: 'ana-pc', group: CONV })
  const added = await native({
    op: 'add', name: 'ana-pc', group: CONV,
    keyPackages: brunoWeb.keyPackages(1).map(b64), directory: forNative(directory),
  })
  assert.equal(added.epoch, 0)
  let groupInfo = raw(await native({ op: 'confirm', name: 'ana-pc', group: CONV }))
  assert.equal(brunoWeb.join(raw(added.welcome)), CONV)
  assert.deepEqual(brunoWeb.members(CONV).map(who), ['ana/pc', 'bruno/web'])
  assert.ok(brunoDisk.save(brunoWeb) > 0)
  assert.deepEqual(inspect(raw(added.commit)), { kind: 'commit', group: CONV, epoch: 0 })
  step('native creates the group, web joins from the welcome')

  // Messages both ways.
  let sent = raw(await native({ op: 'say', name: 'ana-pc', group: CONV, text: 'do nativo: até as 9 ☕' }))
  assert.deepEqual(brunoWeb.process(CONV, sent), {
    kind: 'message', from: { user: 'ana', device: 'pc' },
    envelope: { type: 'text', text: 'do nativo: até as 9 ☕', attachments: [] },
  })
  sent = brunoWeb.encrypt(CONV, { type: 'text', text: 'da web: combinado' })
  assert.deepEqual(await native({ op: 'process', name: 'ana-pc', group: CONV, message: b64(sent) }),
    { kind: 'message', from: 'bruno/web', text: 'da web: combinado', attachments: 0 })
  assert.deepEqual(brunoWeb.process(CONV, sent), { kind: 'own' })
  step('native -> web and web -> native messages decrypt')

  // A file: the envelope carries its key and hash.
  const file = {
    url: '/uploads/a/9d8c7b6a.bin', key: new Uint8Array(32).fill(7), sha256: new Uint8Array(32).fill(9),
    name: 'mapa.png', contentType: 'image/png', size: 48213, width: 800, height: 600,
  }
  sent = brunoWeb.encrypt(CONV, { type: 'text', text: '', attachments: [file] })
  assert.equal((await native({ op: 'process', name: 'ana-pc', group: CONV, message: b64(sent) })).attachments, 1)
  assert.throws(
    () => brunoWeb.encrypt(CONV, { type: 'text', text: 'x', attachments: [{ ...file, url: 'https://example.com/x' }] }),
    { code: 'Envelope' },
  )
  step('an attachment travels in the envelope; one that is not an upload of this server is refused')

  // Ana opens the web app too: a new device, joining by external commit.
  const anaWeb = Device.create('ana', 'web')
  const anaDisk = new Disk()
  directory.push({ user: 'ana', device: 'web', signatureKey: anaWeb.signatureKey() })
  assert.deepEqual(brunoWeb.review(CONV, directory, USERS).missing, [{ user: 'ana', device: 'web' }])
  const joined = anaWeb.joinExternal(groupInfo)
  assert.equal(joined.epoch, 1)
  anaDisk.save(anaWeb)
  const expected = { kind: 'commit', from: 'ana/web', epoch: 2, added: ['ana/web'], removed: [], removedSelf: false }
  assert.deepEqual(await native({ op: 'process', name: 'ana-pc', group: CONV, message: b64(joined.commit) }), expected)
  const seen = brunoWeb.process(CONV, joined.commit)
  assert.deepEqual([seen.kind, who(seen.from), seen.epoch, seen.added.map(who)], ['commit', 'ana/web', 2, ['ana/web']])
  assert.deepEqual(brunoWeb.review(CONV, directory, USERS), { unexpected: [], missing: [] })
  sent = anaWeb.encrypt(CONV, { type: 'text', text: 'aparelho novo' })
  assert.equal((await native({ op: 'process', name: 'ana-pc', group: CONV, message: b64(sent) })).text, 'aparelho novo')
  assert.equal(brunoWeb.process(CONV, sent).envelope.text, 'aparelho novo')
  step('a new web device joins by external commit; native and web accept it and report it')

  // The web app is closed and opened again: its saved entries come back.
  anaDisk.save(anaWeb)
  anaWeb.free()
  const anaWebAgain = Device.restore(anaDisk.list())
  assert.deepEqual(anaWebAgain.identity(), { user: 'ana', device: 'web' })
  assert.equal(anaDisk.save(anaWebAgain), 0)
  sent = raw(await native({ op: 'say', name: 'ana-pc', group: CONV, text: 'depois de reabrir' }))
  assert.equal(anaWebAgain.process(CONV, sent).envelope.text, 'depois de reabrir')
  brunoWeb.process(CONV, sent)
  assert.ok(anaDisk.save(anaWebAgain) > 0)
  step(`web state survives a restart (${anaDisk.entries.size} entries)`)

  // The saved state has one format: what the web saved loads in the native build.
  const entries = anaDisk.list().map(([key, value]) => [b64(key), b64(value)])
  await native({ op: 'restore', name: 'ana-web-on-native', entries })
  assert.deepEqual(await native({ op: 'members', name: 'ana-web-on-native', group: CONV }), ['ana/pc', 'ana/web', 'bruno/web'])
  step('a state saved by the web build loads in the native build')

  // Native removes Bruno's web device (session revoked: the server no longer lists it).
  const listed = directory.filter((d) => who(d) !== 'bruno/web')
  assert.deepEqual(anaWebAgain.review(CONV, listed, USERS).unexpected.map((u) => [who(u), u.problem]), [['bruno/web', 'notListed']])
  const removal = await native({ op: 'remove', name: 'ana-pc', group: CONV, devices: [{ user: 'bruno', device: 'web' }] })
  await native({ op: 'confirm', name: 'ana-pc', group: CONV })
  assert.equal(brunoWeb.process(CONV, raw(removal.commit)).removedSelf, true)
  assert.equal(brunoWeb.isMember(CONV), false)
  assert.deepEqual(anaWebAgain.process(CONV, raw(removal.commit)).removed, [{ user: 'bruno', device: 'web' }])
  sent = raw(await native({ op: 'say', name: 'ana-pc', group: CONV, text: 'sem o Bruno' }))
  assert.throws(() => brunoWeb.process(CONV, sent), { code: 'NotAMember' })
  assert.equal(anaWebAgain.process(CONV, sent).envelope.text, 'sem o Bruno')
  assert.throws(() => anaWebAgain.process(CONV, raw(removal.commit)), { code: 'WrongEpoch' })
  step('native removes a web device; it can no longer read, and errors carry their code')

  // The other direction: the web creates a conversation and adds a native device.
  const CONV2 = '9d8c7b6a-0000-4000-8000-000000000002:0'
  const carlaPc = await native({ op: 'create', name: 'carla-pc', user: 'carla', device: 'pc' })
  const carlaPackage = raw(await native({ op: 'key_package', name: 'carla-pc' }))
  const directory2 = [
    { user: 'bruno', device: 'web', signatureKey: brunoWeb.signatureKey() },
    { user: 'carla', device: 'pc', signatureKey: raw(carlaPc.signatureKey) },
  ]
  brunoWeb.createGroup(CONV2)
  assert.throws(() => brunoWeb.add(CONV2, [carlaPackage], directory2.slice(0, 1)), { code: 'NotInDirectory' })
  const added2 = brunoWeb.add(CONV2, [carlaPackage], directory2)
  const groupInfo2 = brunoWeb.confirmCommit(CONV2)
  assert.equal(await native({ op: 'join', name: 'carla-pc', welcome: b64(added2.welcome) }), CONV2)
  sent = raw(await native({ op: 'say', name: 'carla-pc', group: CONV2, text: 'oi da Carla' }))
  assert.deepEqual(brunoWeb.process(CONV2, sent).from, { user: 'carla', device: 'pc' })
  step('web creates a group, native joins from the welcome')

  // And a native device joining a web-made group by external commit.
  await native({ op: 'create', name: 'carla-laptop', user: 'carla', device: 'laptop' })
  const joined2 = await native({ op: 'join_external', name: 'carla-laptop', groupInfo: b64(groupInfo2) })
  assert.deepEqual(brunoWeb.process(CONV2, raw(joined2.commit)).added, [{ user: 'carla', device: 'laptop' }])
  await native({ op: 'process', name: 'carla-pc', group: CONV2, message: joined2.commit })
  sent = brunoWeb.encrypt(CONV2, { type: 'text', text: 'bem-vinda' })
  assert.equal((await native({ op: 'process', name: 'carla-laptop', group: CONV2, message: b64(sent) })).text, 'bem-vinda')
  step('a new native device joins a web-made group by external commit')

  // A state saved by the native build loads in the web build.
  const saved = await native({ op: 'save', name: 'carla-laptop' })
  const carlaOnWeb = Device.restore(saved.put.map(([key, value]) => [raw(key), raw(value)]))
  assert.deepEqual(carlaOnWeb.members(CONV2).map(who), ['bruno/web', 'carla/laptop', 'carla/pc'])
  step('a state saved by the native build loads in the web build')

  console.log('\nnative and WebAssembly builds of dissonance-e2ee interoperate.')
}

main()
  .catch((e) => {
    console.error(`\nFAILED: ${e.stack ?? e.message}`)
    process.exitCode = 1
  })
  .finally(() => child.stdin.end())
