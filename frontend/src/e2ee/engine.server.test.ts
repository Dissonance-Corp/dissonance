// @vitest-environment node
/**
 * The package's engine on the browser's store, against a running backend: what worker.ts
 * puts together, without the worker. Skipped unless a backend is given:
 *
 *   # backend with REGISTRATION=open; on an empty database the first account needs the
 *   # setup code from the backend log
 *   DISSONANCE_E2E_URL=http://localhost:4000 DISSONANCE_SETUP_CODE=<code> npx vitest run src/e2ee/engine.server.test.ts
 *
 * The flows themselves are covered where the engine lives
 * (desktop-native/crates/dissonance-e2ee-wasm/tests/engine.mjs); this is about the store.
 */
import 'fake-indexeddb/auto'
import { IDBFactory } from 'fake-indexeddb'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { PKG } from '../../scripts/e2ee-source.mjs'
import { Engine, initSync, type StoredMessage, type Transport } from './pkg/dissonance_e2ee_wasm.js'
import { IdbStore, databaseName } from './store'

const BASE = process.env.DISSONANCE_E2E_URL
const PASSWORD = 'correct horse battery'

interface Account {
  id: string
  username: string
}

async function call<T = Record<string, never>>(token: string | null, method: string, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = { 'content-type': 'application/json' }
  if (token) headers.authorization = `Bearer ${token}`
  const answer = await fetch(BASE + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) })
  const text = await answer.text()
  if (!answer.ok) throw new Error(`${method} ${path}: ${answer.status} ${text}`)
  return (text ? JSON.parse(text) : {}) as T
}

async function register(name: string): Promise<Account> {
  const username = name + crypto.randomUUID().replace(/-/g, '').slice(0, 10)
  const body: Record<string, string> = { username, password: PASSWORD, password_confirmation: PASSWORD, display_name: name }
  const health = await (await fetch(`${BASE}/health`)).json()
  if (health.auth?.bootstrap === true) body.invite_code = process.env.DISSONANCE_SETUP_CODE ?? ''
  const created = await call<{ userId: string }>(null, 'POST', '/auth/password/register', body)
  return { id: created.userId, username }
}

const signIn = async (account: Account) =>
  (await call<{ token: string }>(null, 'POST', '/auth/password/login', { username: account.username, password: PASSWORD })).token

const transportOf =
  (token: string): Transport =>
  async (method, path, body) => {
    const headers: Record<string, string> = { authorization: `Bearer ${token}` }
    if (body !== undefined) headers['content-type'] = 'application/json'
    const answer = await fetch(BASE + path, { method, headers, body })
    return { status: answer.status, body: await answer.text() }
  }

const textOf = (message: StoredMessage) => (message.body.type === 'text' ? message.body.text : `<${message.body.type}>`)

describe.skipIf(!BASE)('the engine on the browser store, against a real server', () => {
  beforeAll(() => {
    initSync({ module: readFileSync(join(PKG, 'dissonance_e2ee_wasm_bg.wasm')) })
  })

  it('keeps a device across reloads, seals what it keeps, and erases it on signing out', async () => {
    const [ana, bruno] = [await register('ana'), await register('bruno')]
    const [anaToken, brunoToken] = [await signIn(ana), await signIn(bruno)]
    await call(anaToken, 'POST', '/api/friends/requests', { target: bruno.id })
    const requests = await call<{ data: { incoming: Array<{ id: string; user: { id: string } }> } }>(brunoToken, 'GET', '/api/friends/requests')
    await call(brunoToken, 'POST', `/api/friends/requests/${requests.data.incoming.find((r) => r.user.id === ana.id)?.id}/accept`)
    const conv = (await call<{ data: { id: string } }>(anaToken, 'POST', '/api/dm', { userId: bruno.id })).data.id

    // Each of them in a browser of their own.
    const [anasBrowser, brunosBrowser] = [new IDBFactory(), new IDBFactory()]
    let anaStore = await IdbStore.open(ana.id, anasBrowser)
    let anaEngine = await Engine.open(transportOf(anaToken), anaStore, ana.id)
    const brunoEngine = await Engine.open(transportOf(brunoToken), await IdbStore.open(bruno.id, brunosBrowser), bruno.id)

    await anaEngine.enable(conv, false)
    await brunoEngine.enable(conv, false)
    const sent = await anaEngine.send(conv, { type: 'text', text: 'segredo até as 9 ☕' })
    expect((await brunoEngine.check(conv)).map((u) => u.kind === 'message' && textOf(u.message))).toEqual(['segredo até as 9 ☕'])
    await brunoEngine.send(conv, { type: 'text', text: 'combinado' })
    await anaEngine.check(conv)
    await anaEngine.send(conv, { type: 'edit', target: sent.event.messageId ?? '', text: 'segredo até as 10' })
    expect((await anaEngine.messages(conv)).map(textOf)).toEqual(['segredo até as 10', 'combinado'])

    // The page reloads: the same device, with its messages, and it goes on talking.
    const device = anaEngine.deviceId
    anaEngine.free()
    anaStore.close()
    anaStore = await IdbStore.open(ana.id, anasBrowser)
    anaEngine = await Engine.open(transportOf(anaToken), anaStore, ana.id)
    expect(anaEngine.deviceId).toBe(device)
    expect((await anaEngine.messages(conv)).map(textOf)).toEqual(['segredo até as 10', 'combinado'])
    await brunoEngine.send(conv, { type: 'text', text: 'depois de recarregar' })
    expect((await anaEngine.check(conv)).map((u) => u.kind === 'message' && textOf(u.message))).toEqual(['depois de recarregar'])
    await anaEngine.send(conv, { type: 'text', text: 'ainda sou eu' })
    expect((await brunoEngine.check(conv)).map((u) => u.kind === 'message' && textOf(u.message))).toContain('ainda sou eu')

    // What a copy of the browser's files would show: no text, anywhere.
    const opening = anasBrowser.open(databaseName(ana.id))
    const db = await new Promise<IDBDatabase>((resolve) => (opening.onsuccess = () => resolve(opening.result)))
    const dump = async (name: string) => {
      const request = db.transaction(name).objectStore(name).getAll()
      const rows = await new Promise<Array<{ sealed: Uint8Array }>>((resolve) => (request.onsuccess = () => resolve(request.result)))
      return rows.map((row) => new TextDecoder('latin1').decode(row.sealed)).join('|')
    }
    const [state, messages] = [await dump('state'), await dump('messages')]
    expect(state.length).toBeGreaterThan(1000)
    expect(messages).not.toContain('segredo')
    expect(messages).not.toContain('combinado')
    // An MLS state entry in the clear would name the conversation's group.
    expect(state).not.toContain(conv)
    db.close()

    // Signing out leaves nothing behind.
    await anaEngine.signOut()
    const after = await IdbStore.open(ana.id, anasBrowser)
    expect(await after.stateEntries()).toEqual([])
    expect(await after.messages(conv)).toEqual([])
  }, 60_000)
})
