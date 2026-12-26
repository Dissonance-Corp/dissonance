// @vitest-environment node
import 'fake-indexeddb/auto'
import { IDBFactory } from 'fake-indexeddb'
import { describe, expect, it } from 'vitest'
import type { Batch, StoreOp } from './pkg/dissonance_e2ee_wasm'
import { IdbStore, databaseName } from './store'

const bytes = (text: string) => new TextEncoder().encode(text)
const text = (value: Uint8Array | undefined) => (value ? new TextDecoder().decode(value) : undefined)
const batch = (ops: StoreOp[], put: Array<[string, string]> = [], remove: string[] = []): Batch => ({
  put: put.map(([key, value]) => [bytes(key), bytes(value)]),
  delete: remove.map(bytes),
  ops,
})
const message = (messageId: string, seq: number, value: string, conversationId = 'conv'): StoreOp => ({
  op: 'putMessage',
  messageId,
  conversationId,
  seq,
  value: bytes(value),
})
const notice = (seq: number, value: string, conversationId = 'conv'): StoreOp => ({ op: 'addNotice', conversationId, seq, value: bytes(value) })

/** The database as a copy of the browser's files would show it. */
async function raw(factory: IDBFactory, user = 'ana'): Promise<IDBDatabase> {
  const opening = factory.open(databaseName(user))
  return new Promise((resolve, reject) => {
    opening.onsuccess = () => resolve(opening.result)
    opening.onerror = () => reject(opening.error)
  })
}

function rows(db: IDBDatabase, name: string): Promise<unknown[]> {
  const request = db.transaction(name).objectStore(name).getAll()
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}

function change(db: IDBDatabase, name: string, work: (store: IDBObjectStore) => void): Promise<void> {
  const tx = db.transaction(name, 'readwrite')
  work(tx.objectStore(name))
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve()
    tx.onerror = () => reject(tx.error)
  })
}

describe('the browser store of the encryption engine', () => {
  it('gives messages back in order, and an edit replaces the message', async () => {
    const store = await IdbStore.open('ana', new IDBFactory())
    await store.write(batch([message('m2', 7, 'segunda'), message('m1', 4, 'primeira'), message('x1', 5, 'de outra conversa', 'other')]))
    expect((await store.messages('conv')).map(text)).toEqual(['primeira', 'segunda'])
    await store.write(batch([message('m1', 4, 'primeira, editada')]))
    expect((await store.messages('conv')).map(text)).toEqual(['primeira, editada', 'segunda'])
    expect(text(await store.message('m2'))).toBe('segunda')
    expect(await store.message('nope')).toBeUndefined()
    await store.write(batch([{ op: 'deleteMessage', messageId: 'm2' }]))
    expect((await store.messages('conv')).map(text)).toEqual(['primeira, editada'])
  })

  it('writes a batch whole, and a new device starts clean but keeps the messages', async () => {
    const store = await IdbStore.open('ana', new IDBFactory())
    await store.write(
      batch(
        [
          { op: 'setCursor', conversationId: 'conv', generation: 0, seq: 4 },
          message('m1', 4, 'guardada'),
          { op: 'putOutbox', hash: bytes('h1'), conversationId: 'conv', value: bytes('esperando') },
          notice(4, 'entrou de novo'),
        ],
        [['k1', 'um'], ['k2', 'dois']],
      ),
    )
    expect((await store.stateEntries()).map(([key, value]) => [text(key), text(value)])).toEqual([['k1', 'um'], ['k2', 'dois']])
    expect(await store.cursor('conv')).toEqual({ generation: 0, seq: 4 })
    expect(text(await store.outbox(bytes('h1')))).toBe('esperando')
    expect(await store.outbox(bytes('h2'))).toBeUndefined()

    await store.write(batch([{ op: 'deleteOutbox', hash: bytes('h1') }], [['k1', 'um, de novo']], ['k2']))
    expect((await store.stateEntries()).map(([key, value]) => [text(key), text(value)])).toEqual([['k1', 'um, de novo']])
    expect(await store.outbox(bytes('h1'))).toBeUndefined()

    // The new device's state is in the same batch that forgets the old one.
    await store.write(batch([{ op: 'putOutbox', hash: bytes('h3'), conversationId: 'conv', value: bytes('x') }]))
    await store.write(batch([{ op: 'resetDevice' }], [['novo', 'aparelho novo']]))
    expect((await store.stateEntries()).map(([key]) => text(key))).toEqual(['novo'])
    expect(await store.cursor('conv')).toBeUndefined()
    expect(await store.outbox(bytes('h3'))).toBeUndefined()
    expect((await store.messages('conv')).map(text)).toEqual(['guardada'])
    expect((await store.notices('conv')).map(text)).toEqual(['entrou de novo'])

    await store.write(batch([{ op: 'clearCursor', conversationId: 'conv' }, { op: 'wipe' }]))
    expect(await store.stateEntries()).toEqual([])
    expect(await store.messages('conv')).toEqual([])
    expect(await store.notices('conv')).toEqual([])
  })

  it('writes nothing of a batch that fails', async () => {
    const store = await IdbStore.open('ana', new IDBFactory())
    const broken = { op: 'setCursor', conversationId: undefined, generation: 0, seq: 1 } as unknown as StoreOp
    await expect(store.write(batch([message('m1', 1, 'não fica'), broken], [['k1', 'nem isto']]))).rejects.toBeTruthy()
    expect(await store.messages('conv')).toEqual([])
    expect(await store.stateEntries()).toEqual([])
    // And the store still works.
    await store.write(batch([message('m1', 1, 'fica')]))
    expect((await store.messages('conv')).map(text)).toEqual(['fica'])
  })

  it('keeps notices in the order they were added', async () => {
    const store = await IdbStore.open('ana', new IDBFactory())
    await store.write(batch([notice(9, 'primeiro'), notice(3, 'segundo'), notice(3, 'de outra', 'other')]))
    await store.write(batch([notice(5, 'terceiro')]))
    expect((await store.notices('conv')).map(text)).toEqual(['primeiro', 'segundo', 'terceiro'])
    expect((await store.notices('other')).map(text)).toEqual(['de outra'])
  })

  it('is still there when the page opens again, and each account has its own', async () => {
    const factory = new IDBFactory()
    const first = await IdbStore.open('ana', factory)
    await first.write(batch([message('m1', 1, 'de ontem'), { op: 'setCursor', conversationId: 'conv', generation: 2, seq: 1 }], [['k1', 'estado']]))
    first.close()

    const again = await IdbStore.open('ana', factory)
    expect((await again.stateEntries()).map(([key, value]) => [text(key), text(value)])).toEqual([['k1', 'estado']])
    expect((await again.messages('conv')).map(text)).toEqual(['de ontem'])
    expect(await again.cursor('conv')).toEqual({ generation: 2, seq: 1 })

    const other = await IdbStore.open('bruno', factory)
    expect(await other.stateEntries()).toEqual([])
    expect(await other.messages('conv')).toEqual([])
  })

  it('leaves no text or key readable in the database, and its own key cannot be taken out', async () => {
    const factory = new IDBFactory()
    const store = await IdbStore.open('ana', factory)
    await store.write(
      batch(
        [message('m1', 1, 'segredo-da-mensagem'), notice(1, 'segredo-do-aviso'), { op: 'putOutbox', hash: bytes('h'), conversationId: 'conv', value: bytes('segredo-da-fila') }],
        [['k1', 'segredo-do-estado']],
      ),
    )
    const db = await raw(factory)
    const everything = await Promise.all(['state', 'messages', 'outbox', 'notices'].map((name) => rows(db, name)))
    const dump = everything
      .flat()
      .map((row) => new TextDecoder('latin1').decode((row as { sealed: Uint8Array }).sealed))
      .join('|')
    expect(everything.flat()).toHaveLength(4)
    expect(dump).not.toContain('segredo')

    const [key] = (await rows(db, 'meta')) as CryptoKey[]
    expect(key.extractable).toBe(false)
    await expect(crypto.subtle.exportKey('raw', key)).rejects.toBeTruthy()
  })

  it('does not open a value moved to another row', async () => {
    const factory = new IDBFactory()
    const store = await IdbStore.open('ana', factory)
    await store.write(batch([message('m1', 1, 'da Ana'), message('m2', 2, 'do Bruno')]))
    const db = await raw(factory)
    const [first, second] = (await rows(db, 'messages')) as Array<{ messageId: string; sealed: Uint8Array }>
    await change(db, 'messages', (messages) => messages.put({ ...second, sealed: first.sealed }))

    expect(await store.message('m2')).toBeUndefined()
    expect((await store.messages('conv')).map(text)).toEqual(['da Ana'])
  })

  it('gives no state at all when part of it does not open', async () => {
    const factory = new IDBFactory()
    const store = await IdbStore.open('ana', factory)
    await store.write(batch([], [['k1', 'um'], ['k2', 'dois']]))
    const db = await raw(factory)
    const [first] = (await rows(db, 'state')) as Array<{ key: Uint8Array; sealed: Uint8Array }>
    const damaged = first.sealed.slice()
    damaged[damaged.length - 1] ^= 1
    await change(db, 'state', (state) => state.put({ ...first, sealed: damaged }, '6b31'))
    expect(await store.stateEntries()).toEqual([])
  })

  it('starts clean when its key is gone', async () => {
    const factory = new IDBFactory()
    const store = await IdbStore.open('ana', factory)
    await store.write(batch([message('m1', 1, 'ilegível sem a chave')], [['k1', 'estado']]))
    store.close()
    const db = await raw(factory)
    await change(db, 'meta', (meta) => meta.delete('key'))
    db.close()

    const again = await IdbStore.open('ana', factory)
    expect(await again.stateEntries()).toEqual([])
    expect(await again.messages('conv')).toEqual([])
    await again.write(batch([message('m2', 2, 'nova')]))
    expect((await again.messages('conv')).map(text)).toEqual(['nova'])
  })

  it('can be erased whole', async () => {
    const factory = new IDBFactory()
    const store = await IdbStore.open('ana', factory)
    await store.write(batch([message('m1', 1, 'some')]))
    store.close()
    await IdbStore.destroy('ana', factory)
    expect(await (await IdbStore.open('ana', factory)).messages('conv')).toEqual([])
  })

  it('keeps whom this account verified, sealed, through a new device, until signing out', async () => {
    const factory = new IDBFactory()
    const store = await IdbStore.open('ana', factory)
    expect(await store.verified('bruno')).toBeUndefined()
    await store.write(batch([{ op: 'setVerified', user: 'bruno', value: bytes('impressão do bruno') }]))
    expect(text(await store.verified('bruno'))).toBe('impressão do bruno')

    const db = await raw(factory)
    const [sealed] = (await rows(db, 'verified')) as Uint8Array[]
    expect(new TextDecoder('latin1').decode(sealed)).not.toContain('bruno')
    db.close()

    // A new device takes the place of the old one: what the person judged stays.
    await store.write(batch([{ op: 'resetDevice' }], [['k', 'novo']]))
    expect(text(await store.verified('bruno'))).toBe('impressão do bruno')
    await store.write(batch([{ op: 'clearVerified', user: 'bruno' }]))
    expect(await store.verified('bruno')).toBeUndefined()
    await store.write(batch([{ op: 'setVerified', user: 'carla', value: bytes('x') }]))
    await store.write(batch([{ op: 'wipe' }]))
    expect(await store.verified('carla')).toBeUndefined()
  })

  it('adds the verifications to a database made before them, keeping the rest', async () => {
    const factory = new IDBFactory()
    // A database as version 1 of this file made it, with a message in it.
    const opening = factory.open(databaseName('ana'), 1)
    opening.onupgradeneeded = () => {
      const db = opening.result
      for (const name of ['meta', 'state', 'cursors', 'outbox']) db.createObjectStore(name)
      db.createObjectStore('messages', { keyPath: 'messageId' }).createIndex('byConversation', ['conversationId', 'seq'])
      db.createObjectStore('notices', { autoIncrement: true }).createIndex('byConversation', 'conversationId')
    }
    const old = await new Promise<IDBDatabase>((resolve) => (opening.onsuccess = () => resolve(opening.result)))
    old.close()
    const first = await IdbStore.open('ana', factory)
    await first.write(batch([message('m1', 1, 'de antes')]))
    first.close()

    const store = await IdbStore.open('ana', factory)
    expect((await store.messages('conv')).map(text)).toEqual(['de antes'])
    await store.write(batch([{ op: 'setVerified', user: 'bruno', value: bytes('x') }]))
    expect(text(await store.verified('bruno'))).toBe('x')
  })

  it('keeps the root key of the backup sealed, with what is left to upload, through a new device, until signing out', async () => {
    const factory = new IDBFactory()
    const store = await IdbStore.open('ana', factory)
    expect(await store.backupRoot()).toBeUndefined()
    const root = new Uint8Array(32).fill(9)
    await store.write(batch([{ op: 'setBackupRoot', value: root }, { op: 'queueBackup', ids: ['m:2', 'm:1'] }]))
    expect(await store.backupRoot()).toEqual(root)
    await store.write(batch([{ op: 'queueBackup', ids: ['m:1', 'v:bruno'] }, { op: 'dequeueBackup', ids: ['m:2'] }]))
    expect(await store.backupPending()).toEqual(['m:1', 'v:bruno'])

    const db = await raw(factory)
    const [sealed] = (await rows(db, 'backup')) as Uint8Array[]
    expect(Array.from(sealed).filter((b) => b === 9).length).toBeLessThan(32)
    db.close()

    await store.write(batch([{ op: 'resetDevice' }], [['k', 'novo']]))
    expect(await store.backupRoot()).toEqual(root)
    await store.write(batch([{ op: 'clearBackup' }]))
    expect([await store.backupRoot(), await store.backupPending()]).toEqual([undefined, []])
    await store.write(batch([{ op: 'setBackupRoot', value: root }, { op: 'queueBackup', ids: ['m:1'] }]))
    await store.write(batch([{ op: 'wipe' }]))
    const fresh = await IdbStore.open('ana', factory)
    expect([await fresh.backupRoot(), await fresh.backupPending()]).toEqual([undefined, []])
  })

  it('lists every message and everyone verified, for a backup turned on', async () => {
    const store = await IdbStore.open('ana', new IDBFactory())
    await store.write(batch([message('m1', 1, 'a'), message('x1', 1, 'b', 'other'), { op: 'setVerified', user: 'bruno', value: bytes('x') }]))
    expect((await store.messageIds()).sort()).toEqual(['m1', 'x1'])
    expect(await store.verifiedUsers()).toEqual(['bruno'])
  })

  it('keeps account keys sealed through a new device, until signing out', async () => {
    const store = await IdbStore.open('ana', new IDBFactory())
    const key = new Uint8Array(32).fill(5)
    expect(await store.accountKey('bruno')).toBeUndefined()
    await store.write(batch([{ op: 'setAccountKey', user: 'bruno', value: key }]))
    expect(await store.accountKey('bruno')).toEqual(key)
    await store.write(batch([{ op: 'resetDevice' }], [['k', 'novo']]))
    expect(await store.accountKey('bruno')).toEqual(key)
    await store.write(batch([{ op: 'setAccountKey', user: 'bruno' }]))
    expect(await store.accountKey('bruno')).toBeUndefined()
    await store.write(batch([{ op: 'setAccountKey', user: 'carla', value: key }]))
    await store.write(batch([{ op: 'wipe' }]))
    expect(await store.accountKey('carla')).toBeUndefined()
  })
})
