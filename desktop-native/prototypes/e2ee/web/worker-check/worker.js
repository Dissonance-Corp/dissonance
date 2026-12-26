// What the web app would do, in a Web Worker: run the WebAssembly build, and keep its
// state in IndexedDB, encrypted with a WebCrypto key that cannot be exported.
//
// Message 'first': a first visit. Creates the device and a conversation, saves the state.
// Message 'second': after the browser was closed and opened again. Loads the state and
// reads a message that was sent in the meantime.

import init, { handle } from '../pkg-web/dissonance_e2ee_prototype.js'

const call = (command) => {
  const answer = JSON.parse(handle(JSON.stringify(command)))
  if ('error' in answer) throw new Error(`${command.op}: ${answer.error}`)
  return answer.ok
}

// -- IndexedDB, one store of key -> value ------------------------------------------

const request = (r) => new Promise((resolve, reject) => {
  r.onsuccess = () => resolve(r.result)
  r.onerror = () => reject(r.error)
})
async function openDb() {
  const opening = indexedDB.open('e2ee-prototype', 1)
  opening.onupgradeneeded = () => opening.result.createObjectStore('kv')
  return request(opening)
}
const put = (db, key, value) => request(db.transaction('kv', 'readwrite').objectStore('kv').put(value, key))
const get = (db, key) => request(db.transaction('kv').objectStore('kv').get(key))

// -- the state, sealed with the device's storage key --------------------------------

const utf8 = new TextEncoder()
async function seal(key, state) {
  const iv = crypto.getRandomValues(new Uint8Array(12))
  const data = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, utf8.encode(state))
  return { iv, data }
}
async function unseal(key, sealed) {
  const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: sealed.iv }, key, sealed.data)
  return new TextDecoder().decode(plain)
}

const time = async (fn) => {
  const start = performance.now()
  const value = await fn()
  return [value, +(performance.now() - start).toFixed(2)]
}

const CONV = 'conv-1'

async function first(db) {
  const timings = {}
  // The storage key: generated here, never leaves the browser, not even as bytes.
  const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
  let exportRefused = false
  try {
    await crypto.subtle.exportKey('raw', key)
  } catch {
    exportRefused = true
  }

  ;[, timings.newDevice] = await time(() => call({ op: 'new_device', device: 'me', identity: 'ana/web' }))
  // The other side of the conversation (it would be another computer).
  call({ op: 'new_device', device: 'peer', identity: 'bruno/pc' })
  const peerPackage = call({ op: 'key_package', device: 'peer' })
  let added
  ;[added, timings.createAndAdd] = await time(() => {
    call({ op: 'create_group', device: 'me', group: CONV })
    const a = call({ op: 'add', device: 'me', group: CONV, key_packages: [peerPackage] })
    call({ op: 'merge_pending', device: 'me', group: CONV })
    return a
  })
  call({ op: 'join_welcome', device: 'peer', welcome: added.welcome })

  const messages = []
  ;[, timings.encrypt100] = await time(() => {
    for (let i = 0; i < 100; i++) messages.push(call({ op: 'encrypt', device: 'peer', group: CONV, text: 'see you at 9' }))
  })
  ;[, timings.decrypt100] = await time(() => {
    for (const message of messages) call({ op: 'process', device: 'me', group: CONV, message })
  })

  // Sent while this browser is closed: the server will deliver it on the next visit.
  const pending = call({ op: 'encrypt', device: 'peer', group: CONV, text: 'sent while you were away' })

  let sealed
  ;[sealed, timings.exportAndSeal] = await time(async () => seal(key, call({ op: 'export_state', device: 'me' })))
  ;[, timings.writeIndexedDb] = await time(async () => {
    await put(db, 'key', key)
    await put(db, 'state', sealed)
    await put(db, 'pending', pending)
  })
  return { exportRefused, sealedBytes: sealed.data.byteLength, timings }
}

async function second(db) {
  const timings = {}
  const key = await get(db, 'key')
  const sealed = await get(db, 'state')
  if (!key || !sealed) throw new Error('nothing was saved by the first visit')
  ;[, timings.unsealAndImport] = await time(async () =>
    call({ op: 'import_state', device: 'me', state: await unseal(key, sealed) }),
  )
  const got = call({ op: 'process', device: 'me', group: CONV, message: await get(db, 'pending') })
  // And it can still write.
  call({ op: 'encrypt', device: 'me', group: CONV, text: 'back' })
  return {
    keyIsCryptoKey: key instanceof CryptoKey,
    keyExtractable: key.extractable,
    members: call({ op: 'members', device: 'me', group: CONV }),
    read: got,
    timings,
  }
}

onmessage = async ({ data: phase }) => {
  try {
    const [, load] = await time(() => init())
    const db = await openDb()
    const result = phase === 'second' ? await second(db) : await first(db)
    postMessage({ phase, loadAndCompileMs: load, ...result })
  } catch (e) {
    postMessage({ phase, error: String(e?.message ?? e) })
  }
}
