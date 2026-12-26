// A native build and a WebAssembly build of the same crate, talking to each other.
// This script plays the server: it carries the bytes from one side to the other.
//
//   node web/interop.mjs <path to the native `interop` example>
//
// Build both sides first: see README.md.

import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { createRequire } from 'node:module'
import assert from 'node:assert/strict'

const require = createRequire(import.meta.url)
const wasmPkg = require('./pkg-node/dissonance_e2ee_prototype.js')

const nativePath = process.argv[2]
if (!nativePath) {
  console.error('usage: node web/interop.mjs <native interop binary>')
  process.exit(2)
}

// -- the two sides, with the same call shape --------------------------------------

const child = spawn(nativePath, { stdio: ['pipe', 'pipe', 'inherit'] })
const answers = []
createInterface({ input: child.stdout }).on('line', (line) => answers.shift()?.(line))

function unwrap(answer, command) {
  const parsed = JSON.parse(answer)
  if ('error' in parsed) throw new Error(`${command.op} (${command.device}): ${parsed.error}`)
  return parsed.ok
}

const native = (command) =>
  new Promise((resolve, reject) => {
    answers.push((line) => {
      try {
        resolve(unwrap(line, command))
      } catch (e) {
        reject(e)
      }
    })
    child.stdin.write(JSON.stringify(command) + '\n')
  })

const wasm = async (command) => unwrap(wasmPkg.handle(JSON.stringify(command)), command)

const step = (text) => console.log(`  ok  ${text}`)

// -- the scenario -----------------------------------------------------------------

async function main() {
  const CONV = 'conv-1'

  // Ana on the native app, Bruno on the web.
  await native({ op: 'new_device', device: 'ana-pc', identity: 'ana/pc' })
  await wasm({ op: 'new_device', device: 'bruno-web', identity: 'bruno/web' })
  const brunoPackage = await wasm({ op: 'key_package', device: 'bruno-web' })

  // Native creates the conversation and adds the web device.
  await native({ op: 'create_group', device: 'ana-pc', group: CONV })
  const added = await native({ op: 'add', device: 'ana-pc', group: CONV, key_packages: [brunoPackage] })
  let { group_info: groupInfo } = await native({ op: 'merge_pending', device: 'ana-pc', group: CONV })
  const joined = await wasm({ op: 'join_welcome', device: 'bruno-web', welcome: added.welcome })
  assert.equal(joined.group, CONV)
  assert.deepEqual(await wasm({ op: 'members', device: 'bruno-web', group: CONV }), ['ana/pc', 'bruno/web'])
  step('native creates the group, web joins from the welcome')

  // Messages both ways.
  let sent = await native({ op: 'encrypt', device: 'ana-pc', group: CONV, text: 'do nativo: até as 9 ☕' })
  let got = await wasm({ op: 'process', device: 'bruno-web', group: CONV, message: sent })
  assert.deepEqual(got, { kind: 'message', from: 'ana/pc', text: 'do nativo: até as 9 ☕' })
  sent = await wasm({ op: 'encrypt', device: 'bruno-web', group: CONV, text: 'da web: combinado' })
  got = await native({ op: 'process', device: 'ana-pc', group: CONV, message: sent })
  assert.deepEqual(got, { kind: 'message', from: 'bruno/web', text: 'da web: combinado' })
  step('native -> web and web -> native messages decrypt')

  // Ana opens the web app too: a new device, joining by external commit with the group
  // information the server keeps. Nobody else has to be online.
  await wasm({ op: 'new_device', device: 'ana-web', identity: 'ana/web' })
  const external = await wasm({ op: 'join_external', device: 'ana-web', group_info: groupInfo })
  for (const [side, device] of [[native, 'ana-pc'], [wasm, 'bruno-web']]) {
    const commit = await side({ op: 'process', device, group: CONV, message: external.commit })
    assert.deepEqual(commit, { kind: 'commit', from: 'ana/web', epoch: 2, removed_self: false })
  }
  sent = await wasm({ op: 'encrypt', device: 'ana-web', group: CONV, text: 'aparelho novo' })
  for (const [side, device] of [[native, 'ana-pc'], [wasm, 'bruno-web']]) {
    got = await side({ op: 'process', device, group: CONV, message: sent })
    assert.equal(got.text, 'aparelho novo')
  }
  step('a new web device joins by external commit; native and web accept it')

  // The web app is closed and opened again: its state goes out and comes back.
  const state = await wasm({ op: 'export_state', device: 'ana-web' })
  await wasm({ op: 'import_state', device: 'ana-web-reopened', state })
  sent = await native({ op: 'encrypt', device: 'ana-pc', group: CONV, text: 'depois de reabrir' })
  got = await wasm({ op: 'process', device: 'ana-web-reopened', group: CONV, message: sent })
  assert.equal(got.text, 'depois de reabrir')
  await wasm({ op: 'process', device: 'bruno-web', group: CONV, message: sent })
  step(`web state survives a restart (${Math.round((state.length * 3) / 4 / 1024)} KiB)`)

  // A state exported on the web opens on native: the format is the same.
  await native({ op: 'import_state', device: 'ana-web-on-native', state: await wasm({ op: 'export_state', device: 'ana-web-reopened' }) })
  assert.deepEqual(await native({ op: 'members', device: 'ana-web-on-native', group: CONV }), ['ana/pc', 'ana/web', 'bruno/web'])
  step('a state exported by the web build loads in the native build')

  // Native removes Bruno's web device (session revoked).
  const removal = await native({ op: 'remove', device: 'ana-pc', group: CONV, identities: ['bruno/web'] })
  ;({ group_info: groupInfo } = await native({ op: 'merge_pending', device: 'ana-pc', group: CONV }))
  got = await wasm({ op: 'process', device: 'bruno-web', group: CONV, message: removal.commit })
  assert.equal(got.removed_self, true)
  await wasm({ op: 'process', device: 'ana-web-reopened', group: CONV, message: removal.commit })
  sent = await native({ op: 'encrypt', device: 'ana-pc', group: CONV, text: 'sem o Bruno' })
  await assert.rejects(wasm({ op: 'process', device: 'bruno-web', group: CONV, message: sent }))
  got = await wasm({ op: 'process', device: 'ana-web-reopened', group: CONV, message: sent })
  assert.equal(got.text, 'sem o Bruno')
  step('native removes a web device; it can no longer decrypt')

  // The other direction: the web creates a conversation and adds a native device.
  const CONV2 = 'conv-2'
  await native({ op: 'new_device', device: 'carla-pc', identity: 'carla/pc' })
  const carlaPackage = await native({ op: 'key_package', device: 'carla-pc' })
  await wasm({ op: 'create_group', device: 'bruno-web', group: CONV2 })
  const added2 = await wasm({ op: 'add', device: 'bruno-web', group: CONV2, key_packages: [carlaPackage] })
  const { group_info: groupInfo2 } = await wasm({ op: 'merge_pending', device: 'bruno-web', group: CONV2 })
  await native({ op: 'join_welcome', device: 'carla-pc', welcome: added2.welcome })
  sent = await native({ op: 'encrypt', device: 'carla-pc', group: CONV2, text: 'oi da Carla' })
  got = await wasm({ op: 'process', device: 'bruno-web', group: CONV2, message: sent })
  assert.deepEqual(got, { kind: 'message', from: 'carla/pc', text: 'oi da Carla' })
  step('web creates a group, native joins from the welcome')

  // And a native device joining a web-made group by external commit.
  await native({ op: 'new_device', device: 'carla-laptop', identity: 'carla/laptop' })
  const external2 = await native({ op: 'join_external', device: 'carla-laptop', group_info: groupInfo2 })
  await wasm({ op: 'process', device: 'bruno-web', group: CONV2, message: external2.commit })
  await native({ op: 'process', device: 'carla-pc', group: CONV2, message: external2.commit })
  sent = await wasm({ op: 'encrypt', device: 'bruno-web', group: CONV2, text: 'bem-vinda' })
  got = await native({ op: 'process', device: 'carla-laptop', group: CONV2, message: sent })
  assert.equal(got.text, 'bem-vinda')
  step('a new native device joins a web-made group by external commit')

  console.log('\nnative and WebAssembly builds interoperate.')
}

main()
  .catch((e) => {
    console.error(`\nFAILED: ${e.message}`)
    process.exitCode = 1
  })
  .finally(() => child.stdin.end())
