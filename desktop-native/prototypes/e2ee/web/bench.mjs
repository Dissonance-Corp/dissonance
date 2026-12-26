// Size of the WebAssembly package and time of each operation in it (Node):
//   node web/bench.mjs

import { createRequire } from 'node:module'
import { readFileSync } from 'node:fs'
import { gzipSync, brotliCompressSync } from 'node:zlib'
import { performance } from 'node:perf_hooks'

const require = createRequire(import.meta.url)

const wasmFile = new URL('./pkg-node/dissonance_e2ee_prototype_bg.wasm', import.meta.url)
const bytes = readFileSync(wasmFile)
const kib = (n) => `${(n / 1024).toFixed(0)} KiB`
console.log(`package: ${kib(bytes.length)} raw, ${kib(gzipSync(bytes, { level: 9 }).length)} gzip, ${kib(brotliCompressSync(bytes).length)} brotli`)

let t = performance.now()
const pkg = require('./pkg-node/dissonance_e2ee_prototype.js')
console.log(`load and compile: ${(performance.now() - t).toFixed(1)} ms`)

const call = (command) => {
  const answer = JSON.parse(pkg.handle(JSON.stringify(command)))
  if ('error' in answer) throw new Error(`${command.op}: ${answer.error}`)
  return answer.ok
}
const timed = (label, times, fn) => {
  const start = performance.now()
  let last
  for (let i = 0; i < times; i++) last = fn(i)
  console.log(`${label.padEnd(26)} ${((performance.now() - start) / times).toFixed(3).padStart(8)} ms${times > 1 ? ' each' : ''}`)
  return last
}

function groupOf(people) {
  const total = people * 2
  const tag = `g${people}`
  const conv = `conv-${people}`
  console.log(`\n== ${people} people, ${total} devices ==`)
  const names = Array.from({ length: total }, (_, i) => `${tag}-${i}`)
  timed('new device', total, (i) => call({ op: 'new_device', device: names[i], identity: `user${i >> 1}/dev${i & 1}` }))
  const packages = []
  timed('key package', total - 1, (i) => packages.push(call({ op: 'key_package', device: names[i + 1] })))
  let info
  const added = timed('create + add everyone', 1, () => {
    call({ op: 'create_group', device: names[0], group: conv })
    const a = call({ op: 'add', device: names[0], group: conv, key_packages: packages })
    info = call({ op: 'merge_pending', device: names[0], group: conv }).group_info
    return a
  })
  timed('join from welcome', total - 1, (i) => call({ op: 'join_welcome', device: names[i + 1], welcome: added.welcome }))
  const messages = []
  timed('encrypt', 100, () => messages.push(call({ op: 'encrypt', device: names[0], group: conv, text: 'see you at 9' })))
  timed('decrypt', 100, (i) => call({ op: 'process', device: names[1], group: conv, message: messages[i] }))
  const update = timed('key refresh (commit)', 1, () => {
    const u = call({ op: 'update', device: names[1], group: conv })
    info = call({ op: 'merge_pending', device: names[1], group: conv }).group_info
    return u
  })
  timed('process that commit', 1, () => call({ op: 'process', device: names[0], group: conv, message: update.commit }))
  call({ op: 'new_device', device: `${tag}-new`, identity: 'user0/dev9' })
  timed('external join', 1, () => call({ op: 'join_external', device: `${tag}-new`, group_info: info }))
  const state = timed('export state', 1, () => call({ op: 'export_state', device: names[0] }))
  timed('import state', 1, () => call({ op: 'import_state', device: `${tag}-again`, state }))
  console.log(`state: ${kib((state.length * 3) / 4)}`)
}

groupOf(2)
groupOf(10)
