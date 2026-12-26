// The engine of the WebAssembly package against a running backend: what the web app will
// do, without a browser. The same flows as the native app's
// dissonance-core/tests/e2ee_messages_e2e.rs, through the JavaScript API.
//
//   # backend with REGISTRATION=open; on an empty database the first account needs the
//   # setup code from the backend log
//   DISSONANCE_URL=http://localhost:4000 DISSONANCE_SETUP_CODE=<code> \
//     node tests/engine.mjs [<folder of the wasm-bindgen package>]
//
//   node tests/engine.mjs --offline     # only the checks that need no backend
//
// With DISSONANCE_NATIVE_PEER=<the native app's e2ee_peer example>, a native app joins the
// conversation too: the web's engine and the native app's, on the same server.
//
// How to build the package: ../README.md. Needs Node 20 or newer (fetch, crypto).

import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
import { randomUUID } from 'node:crypto'
import assert from 'node:assert/strict'

const args = process.argv.slice(2)
const offline = args.includes('--offline')
const pkgDir = args.find((a) => !a.startsWith('--')) ?? new URL('../pkg-node', import.meta.url).pathname
const { Engine } = createRequire(import.meta.url)(resolve(pkgDir, 'dissonance_e2ee_wasm.js'))

const BASE = process.env.DISSONANCE_URL ?? 'http://localhost:4000'
const PASSWORD = 'correct horse battery'
const step = (text) => console.log(`  ok  ${text}`)
const b64 = (bytes) => Buffer.from(bytes).toString('base64')

// -- the store: what the web app keeps in IndexedDB, here in memory -------------------------

/** Follows the `Store` contract of the package to the letter. */
class MemoryStore {
  state = new Map() // base64 of the key -> [key, value]
  cursors = new Map()
  kept = new Map() // message id -> { conversationId, seq, value }
  sending = new Map() // base64 of the hash -> value
  told = [] // { conversationId, seq, value }
  trusted = new Map() // user -> value
  backupRootValue = undefined
  queued = new Set() // record ids
  accounts = new Map() // user -> account key
  writes = 0

  async stateEntries() {
    return [...this.state.values()]
  }
  async cursor(conversationId) {
    return this.cursors.get(conversationId)
  }
  async message(messageId) {
    return this.kept.get(messageId)?.value
  }
  async messages(conversationId) {
    return [...this.kept.values()]
      .filter((m) => m.conversationId === conversationId)
      .sort((a, b) => a.seq - b.seq)
      .map((m) => m.value)
  }
  async notices(conversationId) {
    return this.told.filter((n) => n.conversationId === conversationId).map((n) => n.value)
  }
  async outbox(hash) {
    return this.sending.get(b64(hash))
  }
  async verified(user) {
    return this.trusted.get(user)
  }
  async verifiedUsers() {
    return [...this.trusted.keys()]
  }
  async messageIds() {
    return [...this.kept.keys()]
  }
  async accountKey(user) {
    return this.accounts.get(user)
  }
  async backupRoot() {
    return this.backupRootValue
  }
  async backupPending() {
    return [...this.queued]
  }
  async write(batch) {
    this.writes += 1
    for (const { op } of batch.ops) {
      if (op === 'resetDevice' || op === 'wipe') {
        this.state.clear()
        this.cursors.clear()
        this.sending.clear()
      }
      if (op === 'wipe') {
        this.kept.clear()
        this.told = []
        this.trusted.clear()
        this.backupRootValue = undefined
        this.queued.clear()
        this.accounts.clear()
      }
    }
    for (const [key, value] of batch.put) this.state.set(b64(key), [key, value])
    for (const key of batch.delete) this.state.delete(b64(key))
    for (const op of batch.ops) {
      if (op.op === 'setCursor') this.cursors.set(op.conversationId, { generation: op.generation, seq: op.seq })
      else if (op.op === 'clearCursor') this.cursors.delete(op.conversationId)
      else if (op.op === 'putMessage') this.kept.set(op.messageId, { conversationId: op.conversationId, seq: op.seq, value: op.value })
      else if (op.op === 'deleteMessage') this.kept.delete(op.messageId)
      else if (op.op === 'putOutbox') this.sending.set(b64(op.hash), op.value)
      else if (op.op === 'deleteOutbox') this.sending.delete(b64(op.hash))
      else if (op.op === 'addNotice') this.told.push({ conversationId: op.conversationId, seq: op.seq, value: op.value })
      else if (op.op === 'setVerified') this.trusted.set(op.user, op.value)
      else if (op.op === 'clearVerified') this.trusted.delete(op.user)
      else if (op.op === 'setBackupRoot') this.backupRootValue = op.value
      else if (op.op === 'setAccountKey') op.value ? this.accounts.set(op.user, op.value) : this.accounts.delete(op.user)
      else if (op.op === 'clearBackup') {
        this.backupRootValue = undefined
        this.queued.clear()
      } else if (op.op === 'queueBackup') op.ids.forEach((id) => this.queued.add(id))
      else if (op.op === 'dequeueBackup') op.ids.forEach((id) => this.queued.delete(id))
      else if (op.op !== 'resetDevice' && op.op !== 'wipe') throw new Error(`unknown op ${op.op}`)
    }
  }
  get empty() {
    const backup = (this.backupRootValue ? 1 : 0) + this.queued.size + this.accounts.size
    return this.state.size + this.cursors.size + this.kept.size + this.sending.size + this.told.length + this.trusted.size + backup === 0
  }
}

// -- the server, as a page reaches it -------------------------------------------------------

const transportOf = (token) => async (method, path, body) => {
  const headers = { authorization: `Bearer ${token}` }
  if (body !== undefined) headers['content-type'] = 'application/json'
  const answer = await fetch(BASE + path, { method, headers, body })
  return { status: answer.status, body: await answer.text() }
}

async function call(token, method, path, body) {
  const headers = { 'content-type': 'application/json' }
  if (token) headers.authorization = `Bearer ${token}`
  const answer = await fetch(BASE + path, { method, headers, body: body && JSON.stringify(body) })
  const text = await answer.text()
  assert.ok(answer.ok, `${method} ${path}: ${answer.status} ${text}`)
  return text ? JSON.parse(text) : undefined
}

async function register(name) {
  const username = name + randomUUID().replaceAll('-', '').slice(0, 10)
  const body = { username, password: PASSWORD, password_confirmation: PASSWORD, display_name: name }
  // An empty database: the first account needs the setup code.
  const health = await (await fetch(`${BASE}/health`)).json()
  if (health.auth?.bootstrap === true) {
    assert.ok(process.env.DISSONANCE_SETUP_CODE, 'DISSONANCE_SETUP_CODE for an empty database')
    body.invite_code = process.env.DISSONANCE_SETUP_CODE
  }
  const created = await call(null, 'POST', '/auth/password/register', body)
  return { id: created.userId, username }
}

/** A new session of the account, as another browser signing in. */
const signIn = async (account) => (await call(null, 'POST', '/auth/password/login', { username: account.username, password: PASSWORD })).token

async function conversationBetween(ana, bruno) {
  const [anaToken, brunoToken] = [await signIn(ana), await signIn(bruno)]
  await call(anaToken, 'POST', '/api/friends/requests', { target: bruno.id })
  const requests = (await call(brunoToken, 'GET', '/api/friends/requests')).data
  const request = requests.incoming.find((r) => r.user.id === ana.id)
  await call(brunoToken, 'POST', `/api/friends/requests/${request.id}/accept`)
  return (await call(anaToken, 'POST', '/api/dm', { userId: bruno.id })).data.id
}

// -- one page with the app open ---------------------------------------------------------------

class App {
  static async open(account, token, store = new MemoryStore()) {
    const app = new App()
    Object.assign(app, { account, token, store, engine: await Engine.open(transportOf(token), store, account.id) })
    return app
  }
  /** What opening the conversation does: catches up, and checks the group's devices. */
  check(conversation) {
    return this.engine.check(conversation)
  }
  async say(conversation, text) {
    const sent = await this.engine.send(conversation, { type: 'text', text })
    // The message it just sent is among what changed, with the id the server gave it.
    const own = sent.updates.find((u) => u.kind === 'message' && u.message.author === this.account.id && textOf(u.message) === text)
    assert.ok(own, `the sent message is not in ${JSON.stringify(sent.updates)}`)
    assert.equal(sent.event.messageId, own.message.messageId)
    assert.equal(sent.event.message.id, own.message.messageId, 'the item carries the message as the server shows it')
    return own.message.messageId
  }
  /** The texts this app has of the conversation, in order. */
  async texts(conversation) {
    return (await this.engine.messages(conversation)).map(textOf)
  }
}

function textOf(message) {
  const { body } = message
  if (body.type === 'text') return body.edited ? `${body.text} (edited)` : body.text
  return `<${body.type}>`
}
const textsIn = (updates) => updates.filter((u) => u.kind === 'message').map((u) => textOf(u.message))
const noticesIn = (updates) => updates.filter((u) => u.kind === 'notice').map((u) => u.notice)
const rejects = (promise, code) => assert.rejects(promise, (e) => e instanceof Error && e.code === code, `expected ${code}`)

// -- a native app, in the same conversation -------------------------------------------------

/** The native app's engine (dissonance-core/examples/e2ee_peer.rs), as JSON lines. */
class NativeApp {
  static async open(path, account, token) {
    const app = new NativeApp()
    app.child = spawn(path, [BASE, token, account.id], { stdio: ['pipe', 'pipe', 'inherit'] })
    app.waiting = []
    createInterface({ input: app.child.stdout }).on('line', (line) => app.waiting.shift()?.(JSON.parse(line)))
    app.child.on('exit', () => app.waiting.splice(0).forEach((done) => done({ error: 'the native app exited' })))
    app.deviceId = (await app.answer()).device
    return app
  }
  answer() {
    return new Promise((done, fail) => this.waiting.push((line) => ('error' in line ? fail(new Error(line.error)) : done(line.ok))))
  }
  ask(command) {
    const answered = this.answer()
    this.child.stdin.write(JSON.stringify(command) + '\n')
    return answered
  }
  close() {
    this.child.stdin.end()
  }
}

async function withANativeApp(path, conv, ana, bruno, anaWeb, brunoWeb) {
  // The server takes 10 messages per person every 10 seconds, and this script writes
  // faster than a person: let the ones sent so far age out.
  await new Promise((done) => setTimeout(done, 10_000))
  // Bruno opens the native app on another computer: it joins from outside.
  const native = await NativeApp.open(path, bruno, await signIn(bruno))
  assert.deepEqual(await native.ask({ op: 'check', conversation: conv }), { texts: [], notices: [] })
  for (const web of [anaWeb, brunoWeb]) {
    const told = noticesIn(await web.check(conv))
    assert.deepEqual(told.filter((n) => n.kind === 'deviceAdded').map((n) => [n.user, n.device]), [[bruno.id, native.deviceId]])
    // Ana had compared her safety number with Bruno: his new device changes it, and she is told.
    const changed = told.filter((n) => n.kind === 'verificationChanged').map((n) => n.user)
    assert.deepEqual(changed, web === anaWeb ? [bruno.id] : [])
  }
  assert.equal(await anaWeb.engine.trust(conv, bruno.id), 'changed')

  // The native app reads the same safety number as the web.
  const fromNative = await native.ask({ op: 'safety', conversation: conv, user: ana.id })
  assert.equal(fromNative.digits, (await brunoWeb.engine.safetyNumber(conv, ana.id)).digits, 'native and web read the same number')

  // Web to native, native to web, and to the same person's other device.
  const fromWeb = await anaWeb.say(conv, 'do navegador ☕')
  assert.deepEqual((await native.ask({ op: 'check', conversation: conv })).texts, ['do navegador ☕'])
  const { messageId } = await native.ask({ op: 'say', conversation: conv, text: 'do app nativo' })
  assert.deepEqual(textsIn(await anaWeb.check(conv)), ['do app nativo'])
  assert.deepEqual(textsIn(await brunoWeb.check(conv)), ['do navegador ☕', 'do app nativo'])
  assert.equal((await anaWeb.engine.message(messageId)).author, bruno.id)

  // Edits cross too, each way.
  await native.ask({ op: 'edit', conversation: conv, target: messageId, text: 'do app nativo, editado' })
  assert.deepEqual(textsIn(await anaWeb.check(conv)), ['do app nativo, editado (edited)'])
  await anaWeb.engine.send(conv, { type: 'edit', target: fromWeb, text: 'do navegador, editado' })
  assert.deepEqual((await native.ask({ op: 'check', conversation: conv })).texts, ['do navegador, editado (edited)'])
  assert.deepEqual((await native.ask({ op: 'texts', conversation: conv })).texts, ['do navegador, editado (edited)', 'do app nativo, editado (edited)'])

  // A web device arrives while the native app is in the group: the native app is told.
  const anaPhone = await App.open(ana, await signIn(ana))
  await anaPhone.check(conv)
  const told = (await native.ask({ op: 'check', conversation: conv })).notices
  assert.deepEqual(told, [{ kind: 'deviceAdded', user: ana.id, device: anaPhone.engine.deviceId }])
  await anaPhone.say(conv, 'do celular')
  assert.deepEqual((await native.ask({ op: 'check', conversation: conv })).texts, ['do celular'])
  await native.ask({ op: 'say', conversation: conv, text: 'chegou' })
  assert.deepEqual(textsIn(await anaPhone.check(conv)), ['chegou'])
  native.close()
  step('a native app and the web read each other: messages, edits and device changes, both ways')
}

// -- checks that need no backend ------------------------------------------------------------

async function withoutAServer() {
  // A server from before end-to-end encryption has no such route.
  const old = async () => ({ status: 404, body: '{"error":"not_found"}' })
  await rejects(Engine.open(old, new MemoryStore(), 'ana'), 'Unsupported')

  // The page could not reach the server: the words are the page's.
  const down = async () => {
    throw new Error('no network')
  }
  await assert.rejects(Engine.open(down, new MemoryStore(), 'ana'), (e) => e.code === 'Server' && e.message === 'no network')
  // Something in front of the server answered with a page that is not JSON.
  const gateway = async () => ({ status: 502, body: '<html>Bad Gateway</html>' })
  await assert.rejects(Engine.open(gateway, new MemoryStore(), 'ana'), (e) => e.code === 'Server' && /502/.test(e.message))

  // A store that fails stops the engine before anything is sent.
  let asked = 0
  const counting = async () => ((asked += 1), { status: 500, body: '' })
  const broken = new MemoryStore()
  broken.write = async () => {
    throw new Error('disk full')
  }
  await assert.rejects(Engine.open(counting, broken, 'ana'), (e) => e.code === 'Store' && /disk full/.test(e.message))
  assert.equal(asked, 0, 'nothing was asked of the server')

  assert.throws(() => Engine.open('not a function', new MemoryStore(), 'ana'), TypeError)
  step('failures of the server, of the network and of the store reach the page by name')
}

// -- the flows ------------------------------------------------------------------------------

async function main() {
  await withoutAServer()
  if (offline) return console.log('offline checks passed')

  const [ana, bruno] = [await register('ana'), await register('bruno')]
  const conv = await conversationBetween(ana, bruno)
  let anaPc = await App.open(ana, await signIn(ana))
  const brunoPc = await App.open(bruno, await signIn(bruno))

  // -- turning it on ----------------------------------------------------------------------
  assert.deepEqual(await anaPc.check(conv), [], 'nothing to read in a conversation that is not encrypted')
  await rejects(anaPc.engine.send(conv, { type: 'text', text: 'cedo demais' }), 'NotEncrypted')
  await anaPc.engine.enable(conv, false)
  const state = (await call(anaPc.token, 'GET', `/api/dm/${conv}/e2ee`)).data
  assert.deepEqual([state.generation, state.epoch], [0, 1])
  // Turning it on again is not a second group: it only catches up.
  await brunoPc.engine.enable(conv, false)
  step('encryption on; the second device joined by welcome')

  // -- messages ---------------------------------------------------------------------------
  const first = await anaPc.say(conv, 'até as 9 ☕')
  assert.deepEqual(textsIn(await brunoPc.check(conv)), ['até as 9 ☕'])
  await brunoPc.say(conv, 'combinado')
  assert.deepEqual(textsIn(await anaPc.check(conv)), ['combinado'])
  assert.deepEqual(await anaPc.texts(conv), ['até as 9 ☕', 'combinado'])
  assert.deepEqual(await brunoPc.texts(conv), ['até as 9 ☕', 'combinado'])
  const one = await brunoPc.engine.message(first)
  assert.deepEqual([one.author, one.conversationId, textOf(one)], [ana.id, conv, 'até as 9 ☕'])
  assert.equal(await brunoPc.engine.message(randomUUID()), undefined)
  // What the store was handed is bytes it cannot read into; nothing is waiting to be sent.
  assert.ok([...anaPc.store.kept.values()].every((m) => m.value instanceof Uint8Array))
  assert.equal(anaPc.store.sending.size, 0)
  step('messages both ways; each side keeps what it decrypted')

  // -- an edit, by its author only --------------------------------------------------------
  await anaPc.engine.send(conv, { type: 'edit', target: first, text: 'até as 10' })
  assert.deepEqual(textsIn(await brunoPc.check(conv)), ['até as 10 (edited)'])
  assert.deepEqual(await anaPc.texts(conv), ['até as 10 (edited)', 'combinado'])
  await rejects(brunoPc.engine.send(conv, { type: 'edit', target: first, text: 'nunca disse isso' }), 'Server')
  assert.equal((await brunoPc.texts(conv))[0], 'até as 10 (edited)')
  step("an edit reaches the other side; someone else's edit is refused")

  // -- what the socket pushes -------------------------------------------------------------
  const before = (await anaPc.store.cursor(conv)).seq
  await brunoPc.say(conv, 'pelo socket')
  const pushed = (await call(anaPc.token, 'GET', `/api/dm/${conv}/e2ee/events?after=${before}`)).events
  assert.equal(pushed.length, 1)
  assert.deepEqual(textsIn(await anaPc.engine.ingest(conv, pushed[0])), ['pelo socket'])
  assert.deepEqual(await anaPc.engine.ingest(conv, pushed[0]), [], 'the same item twice changes nothing')
  assert.deepEqual(await anaPc.engine.sync(conv), [])
  assert.throws(() => anaPc.engine.ingest(conv, { hello: 'there' }), TypeError)
  step('an item pushed on the socket is read as it came')

  // -- many calls at once -----------------------------------------------------------------
  const burst = ['um', 'dois', 'três', 'quatro', 'cinco']
  const [fromAna] = await Promise.all([
    Promise.all(burst.map((text) => anaPc.engine.send(conv, { type: 'text', text }))),
    brunoPc.engine.send(conv, { type: 'text', text: 'ao mesmo tempo, do Bruno' }),
    anaPc.engine.sync(conv),
  ])
  const seqs = fromAna.map((sent) => sent.event.seq)
  assert.deepEqual(seqs, [...seqs].sort((a, b) => a - b), 'calls on one engine run in the order they were made')
  await anaPc.check(conv)
  await brunoPc.check(conv)
  assert.deepEqual(await anaPc.texts(conv), await brunoPc.texts(conv), "both read the server's order")
  assert.equal((await anaPc.texts(conv)).length, 9)
  step('calls made at once take turns; simultaneous messages end in the same order on both sides')

  // -- a new device of Ana's --------------------------------------------------------------
  const anaLaptop = await App.open(ana, await signIn(ana))
  assert.deepEqual(await anaLaptop.check(conv), [], "it joins with nobody's help, and has no history")
  assert.deepEqual(await anaLaptop.texts(conv), [])
  const laptop = anaLaptop.engine.deviceId
  for (const other of [anaPc, brunoPc]) {
    const added = { conversationId: conv, kind: 'deviceAdded', user: ana.id, device: laptop, by: `${ana.id}/${laptop}` }
    assert.deepEqual(noticesIn(await other.check(conv)).map(({ seq: _, ...notice }) => notice), [added])
  }
  await anaLaptop.say(conv, 'do laptop')
  assert.deepEqual(textsIn(await brunoPc.check(conv)), ['do laptop'])
  assert.deepEqual(textsIn(await anaPc.check(conv)), ['do laptop'])
  await brunoPc.say(conv, 'bem-vindo, laptop')
  assert.deepEqual(textsIn(await anaLaptop.check(conv)), ['bem-vindo, laptop'])
  assert.equal((await brunoPc.engine.notices(conv)).length, 1)
  step('a new device joins from outside; the others are told; it reads from then on')

  // -- safety numbers ---------------------------------------------------------------------
  const number = await anaPc.engine.safetyNumber(conv, bruno.id)
  assert.match(number.digits, /^\d{60}$/)
  assert.deepEqual(await brunoPc.engine.safetyNumber(conv, ana.id), number, 'both read the same number')
  assert.equal(await anaPc.engine.trust(conv, bruno.id), 'unverified')
  await anaPc.engine.verify(conv, bruno.id)
  assert.equal(await anaPc.engine.trust(conv, bruno.id), 'verified')
  await rejects(anaPc.engine.safetyNumber(conv, 'someone-else'), 'NotInGroup')
  step('both read the same safety number; one says it matched')

  // -- the page closes and opens again ------------------------------------------------------
  const pc = anaPc.engine.deviceId
  anaPc.engine.free()
  anaPc = await App.open(ana, anaPc.token, anaPc.store)
  assert.equal(anaPc.engine.deviceId, pc, 'the same device')
  assert.equal((await anaPc.texts(conv)).length, 10, 'its messages are still there')
  await brunoPc.say(conv, 'depois de reabrir')
  assert.deepEqual(textsIn(await anaPc.check(conv)), ['bem-vindo, laptop', 'depois de reabrir'])
  await anaPc.say(conv, 'ainda sou eu')
  assert.deepEqual(textsIn(await brunoPc.check(conv)), ['ainda sou eu'])
  step('a reload keeps the device, its place in the group and its messages')

  // -- a device signs out -------------------------------------------------------------------
  await anaLaptop.engine.signOut()
  assert.ok(anaLaptop.store.empty, 'its store is erased')
  await rejects(anaLaptop.engine.sync(conv), 'Closed')
  await rejects(anaLaptop.engine.signOut(), 'Closed')
  // It asked to leave. The next app that catches up commits it; the other one sees it.
  const seen = [...noticesIn(await brunoPc.check(conv)), ...noticesIn(await anaPc.check(conv))]
  assert.ok(seen.some((n) => n.kind === 'deviceRemoved' && n.device === laptop), JSON.stringify(seen))
  const listed = (await call(brunoPc.token, 'GET', `/api/dm/${conv}/e2ee/devices`)).data
  assert.ok(!listed.some((d) => d.device === laptop))
  // Bruno wrote while the group was changing: his app catches up and sends again.
  await brunoPc.say(conv, 'sem o laptop')
  assert.deepEqual(textsIn(await anaPc.check(conv)), ['sem o laptop'])
  step('signing out leaves the group and erases the store; a message sent across the change still arrives')

  // -- a reset: a new group for the same conversation -----------------------------------------
  await anaPc.engine.enable(conv, true)
  assert.equal((await call(anaPc.token, 'GET', `/api/dm/${conv}/e2ee`)).data.generation, 1)
  await brunoPc.engine.sync(conv)
  await anaPc.say(conv, 'grupo novo')
  assert.deepEqual(textsIn(await brunoPc.check(conv)), ['grupo novo'])
  await brunoPc.say(conv, 'recebido')
  assert.deepEqual(textsIn(await anaPc.check(conv)), ['recebido'])
  // What each one had read before is still on its device.
  assert.ok((await anaPc.texts(conv)).includes('até as 10 (edited)'))
  await anaPc.engine.refreshKeyPackages()
  step('a reset starts a new group; earlier messages stay on the devices')

  if (process.env.DISSONANCE_NATIVE_PEER) {
    await withANativeApp(process.env.DISSONANCE_NATIVE_PEER, conv, ana, bruno, anaPc, brunoPc)
  } else {
    console.log('  --  no native app in the conversation (DISSONANCE_NATIVE_PEER is not set)')
  }

  // -- the backup (docs/e2ee.md section 15) ---------------------------------------------------
  assert.equal((await anaPc.engine.backupStatus()).state, 'off')
  const recoveryKey = await anaPc.engine.enableBackup()
  assert.match(recoveryKey, /^([0-9A-Z]{4} ){12}[0-9A-Z]{4}$/)
  await rejects(anaPc.engine.enableBackup(), 'BackupExists')
  while ((await anaPc.engine.backUp()) > 0);
  const readable = (await anaPc.texts(conv)).filter((t) => t !== '<unreadable>')
  const backedUp = await anaPc.engine.backupStatus()
  // Every message, whom Ana verified, and the record that checks the key.
  assert.deepEqual([backedUp.state, backedUp.pending, backedUp.records], ['on', 0, readable.length + 2])
  assert.ok(backedUp.bytes > 0 && backedUp.maxBytes > backedUp.bytes)
  step('the backup turns on, and what this device keeps goes up')

  // The account key (docs/e2ee.md section 15): the device that turned the backup on signed
  // itself, and the server lists the signature and the key to the others.
  const listedAna = async () =>
    (await call(brunoPc.token, 'GET', `/api/dm/${conv}/e2ee/devices`)).data.filter((d) => d.user === ana.id)
  const pcEntry = (await listedAna()).find((d) => d.device === anaPc.engine.deviceId)
  assert.ok(pcEntry.accountKey && pcEntry.accountSignature, JSON.stringify(pcEntry))
  step('turning the backup on signs this device with the account key')

  const anaTablet = await App.open(ana, await signIn(ana))
  assert.equal((await anaTablet.engine.backupStatus()).state, 'locked')
  // Not signed by Ana's account key yet: it joins no conversation.
  await rejects(anaTablet.engine.check(conv), 'NotSigned')
  await rejects(anaTablet.engine.openBackup(Array(13).fill('0000').join(' ')), 'WrongRecoveryKey')
  assert.equal((await anaTablet.engine.openBackup(recoveryKey.toLowerCase())).length, readable.length)
  assert.deepEqual(await anaTablet.texts(conv), readable)
  // (It does not join the group: this test already made as many commits as the server
  // takes in a minute.)
  assert.ok(anaTablet.store.trusted.has(bruno.id), 'whom Ana verified came too')
  assert.equal((await anaTablet.engine.backupStatus()).pending, 0, 'nothing of it goes up again')
  const tabletEntry = (await listedAna()).find((d) => d.device === anaTablet.engine.deviceId)
  assert.ok(tabletEntry.accountSignature, 'opening the backup signed it')
  await anaPc.say(conv, 'depois do backup')
  assert.equal((await anaTablet.engine.backupStatus()).records, readable.length + 3)
  step('a new device opens the backup with the recovery key and gets the history')

  const newKey = await anaTablet.engine.newRecoveryKey()
  assert.notEqual(newKey, recoveryKey)
  await anaTablet.engine.disableBackup()
  assert.equal((await anaPc.engine.backupStatus()).state, 'off')
  await anaTablet.engine.signOut()
  assert.ok(anaTablet.store.empty)
  await anaPc.check(conv)
  step('a new recovery key, and turning the backup off, from another device')
  console.log('the WebAssembly engine and the server agree')
}

main().catch((e) => {
  console.error(e)
  process.exit(1)
})
