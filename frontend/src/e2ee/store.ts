/**
 * Where a browser keeps what the encryption engine needs (docs/e2ee.md §8): the device's
 * state, how far it read each conversation, the messages it decrypted, what it is sending
 * and what happened to each group.
 *
 * It is one IndexedDB database per account. Everything secret is sealed (AES-GCM) with a
 * key that WebCrypto made and will not hand out: a script can use it while the page is
 * open, but a copy of the browser's files holds no readable message or private key. Each
 * sealed value is tied to its place, so one moved to another row does not open.
 *
 * Only one engine may use the database at a time (worker.ts makes sure of it).
 */
import type { Batch, Cursor, Store, StoreOp } from './pkg/dissonance_e2ee_wasm'

// 2: verifications (safety numbers). 3: the backup (its root key, what is left to upload).
// 4: people's account keys.
const VERSION = 4
const ALL = ['meta', 'state', 'cursors', 'messages', 'outbox', 'notices', 'verified', 'backup', 'backupQueue', 'accounts'] as const
/** What belongs to the device rather than to the account: a new device starts without it. */
const OF_DEVICE = ['state', 'cursors', 'outbox'] as const
const NONCE = 12

export const databaseName = (userId: string) => `dissonance-e2ee:${userId}`

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('')
const utf8 = new TextEncoder()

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

function openDatabase(factory: IDBFactory, name: string): Promise<IDBDatabase> {
  const opening = factory.open(name, VERSION)
  opening.onupgradeneeded = (event) => {
    const db = opening.result
    // What each version added to the one before, from what the database has.
    if (event.oldVersion < 1) created(db)
    // [account id] -> sealed fingerprint: people whose safety number this account compared.
    if (event.oldVersion < 2) db.createObjectStore('verified')
    // 'root' -> the backup's sealed root key (docs/e2ee.md §15).
    if (event.oldVersion < 3) db.createObjectStore('backup')
    // [record id] -> true: records still to upload to the backup.
    if (event.oldVersion < 3) db.createObjectStore('backupQueue')
    // [account id] -> sealed account key, as the server last listed it (docs/e2ee.md §15).
    if (event.oldVersion < 4) db.createObjectStore('accounts')
  }
  return settled(opening)
}

/** What the first version of the database had. */
function created(db: IDBDatabase) {
  db.createObjectStore('meta')
  // [hex of the key] -> { key, sealed }
  db.createObjectStore('state')
  // [conversation] -> { generation, seq }
  db.createObjectStore('cursors')
  db.createObjectStore('messages', { keyPath: 'messageId' }).createIndex('byConversation', ['conversationId', 'seq'])
  // [hex of the hash] -> { conversationId, sealed }
  db.createObjectStore('outbox')
  // Numbered as they are added, which is the order they are shown in.
  db.createObjectStore('notices', { autoIncrement: true }).createIndex('byConversation', 'conversationId')
}

interface StateRow {
  key: Uint8Array
  sealed: Uint8Array
}
interface SealedRow {
  conversationId: string
  sealed: Uint8Array
}
interface MessageRow extends SealedRow {
  messageId: string
  seq: number
}
interface NoticeRow extends SealedRow {
  seq: number
}

const stateLabel = (key: Uint8Array) => `state:${hex(key)}`
const messageLabel = (messageId: string) => `messages:${messageId}`
const outboxLabel = (hash: Uint8Array) => `outbox:${hex(hash)}`
const noticeLabel = (conversationId: string, seq: number) => `notices:${conversationId}:${seq}`
const verifiedLabel = (user: string) => `verified:${user}`
const BACKUP_ROOT = 'backup:root'
const accountLabel = (user: string) => `accounts:${user}`

/** An op with its value already sealed, ready to be written without waiting on anything. */
type Ready = { op: StoreOp; sealed?: Uint8Array }

export class IdbStore implements Store {
  private constructor(
    private readonly db: IDBDatabase,
    private readonly key: CryptoKey,
  ) {}

  /** Opens the account's database, making it (and its key) the first time. */
  static async open(userId: string, factory: IDBFactory = indexedDB): Promise<IdbStore> {
    const db = await openDatabase(factory, databaseName(userId))
    const found: unknown = await settled(db.transaction('meta').objectStore('meta').get('key'))
    if (found && typeof found === 'object' && (found as CryptoKey).type === 'secret') {
      return new IdbStore(db, found as CryptoKey)
    }
    // No key: a new database, or one whose key is gone, and then nothing in it can be
    // opened any more. Start clean.
    const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
    const tx = db.transaction(ALL, 'readwrite')
    for (const name of ALL) tx.objectStore(name).clear()
    tx.objectStore('meta').put(key, 'key')
    await committed(tx)
    return new IdbStore(db, key)
  }

  /** Erases an account's database (for an account that signed out with no engine open). */
  static destroy(userId: string, factory: IDBFactory = indexedDB): Promise<void> {
    return settled(factory.deleteDatabase(databaseName(userId))).then(() => undefined)
  }

  close() {
    this.db.close()
  }

  private async seal(label: string, value: Uint8Array): Promise<Uint8Array> {
    const nonce = crypto.getRandomValues(new Uint8Array(NONCE))
    const params = { name: 'AES-GCM', iv: nonce, additionalData: utf8.encode(label) }
    const sealed = new Uint8Array(await crypto.subtle.encrypt(params, this.key, value))
    const out = new Uint8Array(NONCE + sealed.length)
    out.set(nonce)
    out.set(sealed, NONCE)
    return out
  }

  /** The value, or undefined when it does not open (another key, another place, damage). */
  private async unseal(label: string, sealed: Uint8Array | undefined): Promise<Uint8Array | undefined> {
    if (!sealed || sealed.length <= NONCE) return undefined
    const params = { name: 'AES-GCM', iv: sealed.subarray(0, NONCE), additionalData: utf8.encode(label) }
    try {
      return new Uint8Array(await crypto.subtle.decrypt(params, this.key, sealed.subarray(NONCE)))
    } catch {
      return undefined
    }
  }

  private read(name: (typeof ALL)[number]): IDBObjectStore {
    return this.db.transaction(name).objectStore(name)
  }

  async stateEntries(): Promise<Array<[Uint8Array, Uint8Array]>> {
    const rows: StateRow[] = await settled(this.read('state').getAll())
    const entries: Array<[Uint8Array, Uint8Array]> = []
    for (const row of rows) {
      const value = await this.unseal(stateLabel(row.key), row.sealed)
      // A state with a hole in it is no state: the engine starts a new device.
      if (!value) return []
      entries.push([row.key, value])
    }
    return entries
  }

  async cursor(conversationId: string): Promise<Cursor | undefined> {
    return settled(this.read('cursors').get(conversationId))
  }

  async message(messageId: string): Promise<Uint8Array | undefined> {
    const row: MessageRow | undefined = await settled(this.read('messages').get(messageId))
    return this.unseal(messageLabel(messageId), row?.sealed)
  }

  async messages(conversationId: string): Promise<Uint8Array[]> {
    const ofConversation = IDBKeyRange.bound([conversationId, 0], [conversationId, Number.MAX_SAFE_INTEGER])
    const rows: MessageRow[] = await settled(this.read('messages').index('byConversation').getAll(ofConversation))
    const values = await Promise.all(rows.map((row) => this.unseal(messageLabel(row.messageId), row.sealed)))
    return values.filter((value) => value !== undefined)
  }

  async notices(conversationId: string): Promise<Uint8Array[]> {
    const rows: NoticeRow[] = await settled(this.read('notices').index('byConversation').getAll(IDBKeyRange.only(conversationId)))
    const values = await Promise.all(rows.map((row) => this.unseal(noticeLabel(row.conversationId, row.seq), row.sealed)))
    return values.filter((value) => value !== undefined)
  }

  async verified(user: string): Promise<Uint8Array | undefined> {
    const sealed: Uint8Array | undefined = await settled(this.read('verified').get(user))
    return this.unseal(verifiedLabel(user), sealed)
  }

  async verifiedUsers(): Promise<string[]> {
    return (await settled(this.read('verified').getAllKeys())).map(String)
  }

  async messageIds(): Promise<string[]> {
    return (await settled(this.read('messages').getAllKeys())).map(String)
  }

  async accountKey(user: string): Promise<Uint8Array | undefined> {
    const sealed: Uint8Array | undefined = await settled(this.read('accounts').get(user))
    return this.unseal(accountLabel(user), sealed)
  }

  async backupRoot(): Promise<Uint8Array | undefined> {
    const sealed: Uint8Array | undefined = await settled(this.read('backup').get('root'))
    return this.unseal(BACKUP_ROOT, sealed)
  }

  async backupPending(): Promise<string[]> {
    return (await settled(this.read('backupQueue').getAllKeys())).map(String)
  }

  async outbox(hash: Uint8Array): Promise<Uint8Array | undefined> {
    const row: SealedRow | undefined = await settled(this.read('outbox').get(hex(hash)))
    return this.unseal(outboxLabel(hash), row?.sealed)
  }

  async write(batch: Batch): Promise<void> {
    // Sealing waits on WebCrypto, and an IndexedDB transaction ends as soon as it is left
    // waiting on anything else: everything is sealed first, then written in one go.
    const state = await Promise.all(batch.put.map(async ([key, value]) => ({ key, sealed: await this.seal(stateLabel(key), value) })))
    const ops = await Promise.all(batch.ops.map((op) => this.ready(op)))

    const tx = this.db.transaction(ALL, 'readwrite')
    const written = committed(tx)
    try {
      this.apply(tx, batch, state, ops)
    } catch (error) {
      // Something IndexedDB refused outright: nothing of the batch stays.
      tx.abort()
      await written.catch(() => undefined)
      throw error
    }
    await written
  }

  private apply(tx: IDBTransaction, batch: Batch, state: StateRow[], ops: Ready[]) {
    const of = (name: (typeof ALL)[number]) => tx.objectStore(name)
    const wipe = batch.ops.some((op) => op.op === 'wipe')
    if (wipe) {
      for (const name of ALL) of(name).clear()
    } else if (batch.ops.some((op) => op.op === 'resetDevice')) {
      for (const name of OF_DEVICE) of(name).clear()
    }
    for (const row of state) of('state').put(row, hex(row.key))
    for (const key of batch.delete) of('state').delete(hex(key))
    for (const { op, sealed } of ops) {
      switch (op.op) {
        case 'setCursor':
          of('cursors').put({ generation: op.generation, seq: op.seq }, op.conversationId)
          break
        case 'clearCursor':
          of('cursors').delete(op.conversationId)
          break
        case 'putMessage':
          of('messages').put({ messageId: op.messageId, conversationId: op.conversationId, seq: op.seq, sealed })
          break
        case 'deleteMessage':
          of('messages').delete(op.messageId)
          break
        case 'putOutbox':
          of('outbox').put({ conversationId: op.conversationId, sealed }, hex(op.hash))
          break
        case 'deleteOutbox':
          of('outbox').delete(hex(op.hash))
          break
        case 'addNotice':
          of('notices').add({ conversationId: op.conversationId, seq: op.seq, sealed })
          break
        case 'setVerified':
          of('verified').put(sealed, op.user)
          break
        case 'clearVerified':
          of('verified').delete(op.user)
          break
        case 'setBackupRoot':
          of('backup').put(sealed, 'root')
          break
        case 'clearBackup':
          of('backup').clear()
          of('backupQueue').clear()
          break
        case 'queueBackup':
          for (const id of op.ids) of('backupQueue').put(true, id)
          break
        case 'dequeueBackup':
          for (const id of op.ids) of('backupQueue').delete(id)
          break
        case 'setAccountKey':
          if (sealed) of('accounts').put(sealed, op.user)
          else of('accounts').delete(op.user)
          break
        case 'resetDevice':
        case 'wipe':
          break
      }
    }
  }

  private async ready(op: StoreOp): Promise<Ready> {
    switch (op.op) {
      case 'putMessage':
        return { op, sealed: await this.seal(messageLabel(op.messageId), op.value) }
      case 'putOutbox':
        return { op, sealed: await this.seal(outboxLabel(op.hash), op.value) }
      case 'addNotice':
        return { op, sealed: await this.seal(noticeLabel(op.conversationId, op.seq), op.value) }
      case 'setVerified':
        return { op, sealed: await this.seal(verifiedLabel(op.user), op.value) }
      case 'setBackupRoot':
        return { op, sealed: await this.seal(BACKUP_ROOT, op.value) }
      case 'setAccountKey':
        return { op, sealed: op.value ? await this.seal(accountLabel(op.user), op.value) : undefined }
      default:
        return { op }
    }
  }
}
