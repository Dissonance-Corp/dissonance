/**
 * The encryption worker of a tab (docs/e2ee.md §8): the engine, the browser's store and
 * the requests to the server live here, off the page's thread and out of reach of the
 * page's own objects. client.ts is the page's side.
 *
 * Only the worker that holds the account's lock runs the engine (host.ts); this file
 * brings the browser to it.
 */
import init, { Engine, openAttachment, sealAttachment, type Transport } from './pkg/dissonance_e2ee_wasm.js'
import { Host } from './host'
import { failureOf, type BetweenTabs, type FromPage, type SealedFile, type ToPage } from './protocol'
import { IdbStore } from './store'

/** The worker's global scope, as far as this file uses it (the app's types are a page's). */
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<FromPage>) => void) | null
  postMessage(message: ToPage): void
}

/** A request as the signed-in session: the session cookie goes with it, as from the page. */
const transport: Transport = async (method, path, body) => {
  const headers = body === undefined ? undefined : { 'Content-Type': 'application/json' }
  const answer = await fetch(path, { method, headers, body, credentials: 'include' })
  return { status: answer.status, body: await answer.text() }
}

let loaded: Promise<unknown> | undefined

async function load(): Promise<void> {
  const loading = (loaded ??= init())
  try {
    await loading
  } catch (error) {
    // The package did not download: the next call tries again.
    loaded = undefined
    throw error
  }
}

async function openEngine(userId: string): Promise<Engine> {
  await load()
  const store = await IdbStore.open(userId)
  try {
    return await Engine.open(transport, store, userId)
  } catch (error) {
    store.close()
    throw error
  }
}

/** Encrypts or decrypts a file of a message, and answers the page. */
async function file(data: Extract<FromPage, { type: 'seal' | 'open' }>) {
  const post = scope.postMessage as (message: ToPage, transfer?: Transferable[]) => void
  try {
    await load()
    if (data.type === 'seal') {
      const sealed = sealAttachment(data.bytes) as SealedFile
      post({ type: 'answer', id: data.id, ok: sealed }, [sealed.bytes.buffer])
    } else {
      // A private file's signed link, or a public path: the same origin either way.
      const answer = await fetch(data.url, { credentials: 'include' })
      if (!answer.ok) throw Object.assign(new Error(`HTTP ${answer.status}`), { code: 'Server' })
      const opened = openAttachment(new Uint8Array(await answer.arrayBuffer()), data.key, data.sha256)
      post({ type: 'answer', id: data.id, ok: opened }, [opened.buffer])
    }
  } catch (error) {
    post({ type: 'answer', id: data.id, error: failureOf(error) })
  }
}

let host: Host | undefined

scope.onmessage = ({ data }) => {
  if (data.type === 'seal' || data.type === 'open') return void file(data)
  if (data.type !== 'start') return host?.handle(data)
  if (host) return
  const channel = new BroadcastChannel(`dissonance-e2ee:${data.userId}`)
  host = new Host(data.userId, {
    openEngine,
    eraseStore: (userId) => IdbStore.destroy(userId),
    channel: {
      postMessage: (message) => channel.postMessage(message),
      listen: (heard) => {
        channel.onmessage = (event: MessageEvent<BetweenTabs>) => heard(event.data)
      },
      close: () => channel.close(),
    },
    lock: (name, signal, held) => navigator.locks.request(name, { signal }, held),
    toPage: (message) => scope.postMessage(message),
  })
  host.start()
}
