/**
 * Passphrases of encrypted voice channels (docs/e2ee.md §2, "Calls"): everyone in the call
 * types the same one, and audio, video, screen shares, call chat and files are encrypted
 * with it on each device. The native app keeps them in the OS keychain; here they stay in
 * this browser, in IndexedDB, sealed (AES-GCM) with a key WebCrypto made and will not hand
 * out, so a copy of the browser's files holds none of them. Never sent anywhere.
 */
import { create } from 'zustand'

const DATABASE = 'dissonance-call-keys'
const NONCE = 12
const utf8 = new TextEncoder()

interface CallKeysState {
  /** Voice channels with a passphrase in this browser. */
  channels: ReadonlySet<string>
  /** The room of the call this browser joined encrypted, if any (a channel with a
   *  passphrase, or an encrypted conversation's call, docs/e2ee.md §16). */
  inCall: string | null
}

export const useCallKeys = create<CallKeysState>(() => ({ channels: new Set(), inCall: null }))

function settled<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}

function committed(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve()
    tx.onerror = () => reject(tx.error)
    tx.onabort = () => reject(tx.error ?? new Error('the transaction was aborted'))
  })
}

let opened: Promise<{ db: IDBDatabase; key: CryptoKey }> | null = null

/** The database and its key, made the first time. `factory` is for tests. */
function open(factory: IDBFactory = indexedDB): Promise<{ db: IDBDatabase; key: CryptoKey }> {
  opened ??= (async () => {
    const request = factory.open(DATABASE, 1)
    request.onupgradeneeded = () => {
      request.result.createObjectStore('meta')
      // [channel id] -> sealed passphrase
      request.result.createObjectStore('keys')
    }
    const db = await settled(request)
    const found: unknown = await settled(db.transaction('meta').objectStore('meta').get('key'))
    if (found && typeof found === 'object' && (found as CryptoKey).type === 'secret') return { db, key: found as CryptoKey }
    // No key: nothing in here can be opened any more. Start clean.
    const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
    const tx = db.transaction(['meta', 'keys'], 'readwrite')
    tx.objectStore('keys').clear()
    tx.objectStore('meta').put(key, 'key')
    await committed(tx)
    return { db, key }
  })()
  opened.catch(() => (opened = null))
  return opened
}

const label = (channelId: string) => utf8.encode(`call:${channelId}`)

/** Reads which channels have a passphrase here, for the channel list (once per page). */
export async function loadCallKeys(factory?: IDBFactory): Promise<void> {
  try {
    const { db } = await open(factory)
    const ids = (await settled(db.transaction('keys').objectStore('keys').getAllKeys())).map(String)
    useCallKeys.setState({ channels: new Set(ids) })
  } catch {
    // No IndexedDB here (some private windows): no encrypted channels.
  }
}

/** The passphrase of a voice channel, if this browser has one. */
export async function callKey(channelId: string, factory?: IDBFactory): Promise<string | undefined> {
  try {
    const { db, key } = await open(factory)
    const sealed: Uint8Array | undefined = await settled(db.transaction('keys').objectStore('keys').get(channelId))
    if (!sealed || sealed.length <= NONCE) return undefined
    const params = { name: 'AES-GCM', iv: sealed.subarray(0, NONCE), additionalData: label(channelId) }
    return new TextDecoder().decode(await crypto.subtle.decrypt(params, key, sealed.subarray(NONCE)))
  } catch {
    return undefined
  }
}

/** Keeps a voice channel's passphrase here, or forgets it (`null`). Throws when it cannot. */
export async function setCallKey(channelId: string, passphrase: string | null, factory?: IDBFactory): Promise<void> {
  const { db, key } = await open(factory)
  let sealed: Uint8Array | null = null
  if (passphrase) {
    const nonce = crypto.getRandomValues(new Uint8Array(NONCE))
    const body = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce, additionalData: label(channelId) }, key, utf8.encode(passphrase)))
    sealed = new Uint8Array(NONCE + body.length)
    sealed.set(nonce)
    sealed.set(body, NONCE)
  }
  const tx = db.transaction('keys', 'readwrite')
  if (sealed) tx.objectStore('keys').put(sealed, channelId)
  else tx.objectStore('keys').delete(channelId)
  await committed(tx)
  const channels = new Set(useCallKeys.getState().channels)
  if (sealed) channels.add(channelId)
  else channels.delete(channelId)
  useCallKeys.setState({ channels })
}

/** For tests: forgets the opened database. */
export function resetCallKeysForTests() {
  opened = null
  useCallKeys.setState({ channels: new Set(), inCall: null })
}
