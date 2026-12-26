/**
 * The page's side of end-to-end encryption (docs/e2ee.md): one object per signed-in
 * account. Everything secret happens in a worker (worker.ts); the page asks and is told
 * what changed.
 *
 *   const e2ee = new E2ee(me.id)
 *   await e2ee.open()                       // rejects with code 'Unsupported' on an old server
 *   const stop = e2ee.onUpdates((conversationId, updates) => …)
 *   await e2ee.check(conversationId)        // on opening an encrypted conversation
 *   await e2ee.send(conversationId, { type: 'text', text })
 *
 * A call rejects with an `E2eeError`; its `code` says why (protocol.ts).
 */
import { E2eeError, type Calls, type Envelope, type FromPage, type Op, type SealedFile, type ToPage, type Update } from './protocol'

export { E2eeError } from './protocol'
export type { Attachment, Body, Envelope, Notice, Sent, SequenceItem, StoredMessage, Update } from './protocol'

/** The part of a `Worker` used here. */
export interface WorkerLike {
  postMessage(message: FromPage): void
  /** `heard` gets what the worker posts; `failed` is called if its script does not run. */
  listen(heard: (message: ToPage) => void, failed: () => void): void
  terminate(): void
}

export type UpdatesListener = (conversationId: string, updates: Update[]) => void

interface Waiting {
  resolve(value: unknown): void
  reject(error: E2eeError): void
}

function startWorker(): WorkerLike {
  const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module', name: 'dissonance-e2ee' })
  return {
    postMessage: (message) => worker.postMessage(message),
    listen(heard, failed) {
      worker.onmessage = (event: MessageEvent<ToPage>) => heard(event.data)
      worker.onerror = failed
    },
    terminate: () => worker.terminate(),
  }
}

export class E2ee {
  private count = 0
  private readonly waiting = new Map<number, Waiting>()
  private readonly listeners = new Set<UpdatesListener>()
  /** Why nothing can be asked any more, once that is so. */
  private stopped: E2eeError | undefined
  private askedToPersist = false

  constructor(
    readonly userId: string,
    private readonly worker: WorkerLike = startWorker(),
  ) {
    worker.listen(
      (message) => this.heard(message),
      // The worker's script did not load or broke: nothing it was asked will be answered.
      () => this.stop(new E2eeError({ code: 'Unavailable', message: 'the encryption worker could not start' })),
    )
    worker.postMessage({ type: 'start', userId })
  }

  private heard(message: ToPage) {
    if (message.type === 'updates') {
      for (const listener of this.listeners) listener(message.conversationId, message.updates)
      return
    }
    const waiting = this.waiting.get(message.id)
    if (!waiting) return
    this.waiting.delete(message.id)
    if ('error' in message) waiting.reject(new E2eeError(message.error))
    else waiting.resolve(message.ok)
  }

  private call<K extends Op>(op: K, ...args: Calls[K]['args']): Promise<Calls[K]['result']> {
    if (this.stopped) return Promise.reject(this.stopped)
    const id = ++this.count
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve: resolve as Waiting['resolve'], reject })
      this.worker.postMessage({ type: 'call', id, op, args })
    })
  }

  /** A request the worker answers itself (files), with the same bookkeeping as a call. */
  private ask<T>(message: { type: 'seal'; bytes: Uint8Array } | { type: 'open'; url: string; key: Uint8Array; sha256: Uint8Array }): Promise<T> {
    if (this.stopped) return Promise.reject(this.stopped)
    const id = ++this.count
    return new Promise<T>((resolve, reject) => {
      this.waiting.set(id, { resolve: resolve as Waiting['resolve'], reject })
      this.worker.postMessage({ ...message, id } as FromPage)
    })
  }

  /** Encrypts a file of a message with a key made for it alone (docs/e2ee.md §7). */
  sealFile(bytes: Uint8Array): Promise<SealedFile> {
    return this.ask({ type: 'seal', bytes })
  }

  /**
   * Downloads a file of a message from `url` and decrypts it with the key and hash its
   * message carried. Rejects (`Unreadable`) for anything that is not that file.
   */
  openFile(url: string, key: Uint8Array, sha256: Uint8Array): Promise<Uint8Array> {
    return this.ask({ type: 'open', url, key, sha256 })
  }

  private stop(why: E2eeError) {
    this.stopped ??= why
    for (const waiting of this.waiting.values()) waiting.reject(this.stopped)
    this.waiting.clear()
  }

  /**
   * Makes sure this browser's device is open: registered with the server, with key
   * packages published. Call it once the account is known. Rejects with `Unsupported`
   * on a server without end-to-end encryption.
   */
  async open(): Promise<{ deviceId: string }> {
    const opened = await this.call('open')
    if (!this.askedToPersist) {
      this.askedToPersist = true
      // Without this the browser may clear the store when disk runs low, and the
      // device with it (it then starts over as a new one). Best effort.
      void navigator.storage?.persist?.().catch(() => false)
    }
    return opened
  }

  /** Turns encryption on in a conversation (one way). `reset` starts a new group. */
  enable(conversationId: string, reset = false) {
    return this.call('enable', conversationId, reset)
  }

  /** Catches up and compares the group with the server's device list: on opening a conversation. */
  check(conversationId: string) {
    return this.call('check', conversationId)
  }

  /** Catches up: when a welcome arrives (`e2ee_welcome`) and after reconnecting. */
  sync(conversationId: string) {
    return this.call('sync', conversationId)
  }

  /** The payload of an `e2ee_event` the socket pushed, as it came. */
  ingest(conversationId: string, event: unknown) {
    return this.call('ingest', conversationId, event)
  }

  /** Encrypts and sends a message or an edit. */
  send(conversationId: string, envelope: Envelope, replyTo?: string) {
    return this.call('send', conversationId, envelope, replyTo)
  }

  /** What this browser decrypted of a conversation, in order. */
  messages(conversationId: string) {
    return this.call('messages', conversationId)
  }

  message(messageId: string) {
    return this.call('message', messageId)
  }

  /** What happened to a conversation's group, in order. */
  notices(conversationId: string) {
    return this.call('notices', conversationId)
  }

  refreshKeyPackages() {
    return this.call('refreshKeyPackages')
  }

  /** What this account and `user` compare, in person or over another channel (docs/e2ee.md §6). */
  safetyNumber(conversationId: string, user: string) {
    return this.call('safetyNumber', conversationId, user)
  }

  /** The person compared the safety number with `user` and it matched. */
  verify(conversationId: string, user: string) {
    return this.call('verify', conversationId, user)
  }

  unverify(user: string) {
    return this.call('unverify', user)
  }

  /** Whether this account compared safety numbers with `user`, and whether it still holds. */
  trust(conversationId: string, user: string) {
    return this.call('trust', conversationId, user)
  }

  /** The key of a call in this conversation, or null when it is not encrypted (docs/e2ee.md §16). */
  callKey(conversationId: string) {
    return this.call('callKey', conversationId)
  }

  /** Whether `user`'s safety number comes from their account key (docs/e2ee.md §15). */
  hasAccountKey(user: string) {
    return this.call('hasAccountKey', user)
  }

  /** The account's backup (docs/e2ee.md §15), for this browser. */
  backupStatus() {
    return this.call('backupStatus')
  }

  /** Turns the backup on. Resolves with the recovery key, to show once. */
  enableBackup() {
    return this.call('enableBackup')
  }

  /** A new recovery key for the backup; the old one stops working. */
  newRecoveryKey() {
    return this.call('newRecoveryKey')
  }

  /** Opens the backup with the key the person typed, and restores it: how many messages came back. */
  openBackup(recoveryKey: string) {
    return this.call('openBackup', recoveryKey)
  }

  /** Turns the backup off for the account: the server deletes it. */
  disableBackup() {
    return this.call('disableBackup')
  }

  /**
   * Before the session ends: leaves every group, stops being a device and erases what
   * this browser kept, in every tab of the account.
   */
  signOut() {
    return this.call('signOut')
  }

  /** Told whenever something changes in a conversation, in whichever tab it started. */
  onUpdates(listener: UpdatesListener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** The page is done with this account (it does not sign the device out). */
  close() {
    this.stop(new E2eeError({ code: 'Closed', message: 'the encryption client was closed' }))
    this.listeners.clear()
    this.worker.terminate()
  }
}
