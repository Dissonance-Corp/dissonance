/**
 * One engine per account in a browser, however many tabs are open.
 *
 * Two engines on the same device state would each advance it their own way, and the
 * device would stop being able to read. So every tab's worker asks for the account's lock
 * (Web Locks), and only the one that gets it opens the engine. The others send what their
 * page asks over a BroadcastChannel and get the answer back the same way. When the tab
 * with the engine closes, the browser hands the lock to another, which opens the engine
 * from the store and carries on as the same device.
 *
 * This file has no browser API in it: worker.ts brings the lock, the channel and the
 * engine, and the tests bring fakes.
 */
import { REPEATABLE, failureOf, type Answer, type BetweenTabs, type Calls, type Failure, type FromPage, type Op, type ToPage } from './protocol'
import type { BackupStatus, CallKey, Sent, StoredMessage, Update } from './pkg/dissonance_e2ee_wasm'

/** The part of the package's `Engine` used here. */
export interface EngineLike {
  readonly deviceId: string
  enable(conversationId: string, reset: boolean): Promise<Update[]>
  check(conversationId: string): Promise<Update[]>
  sync(conversationId: string): Promise<Update[]>
  ingest(conversationId: string, event: unknown): Promise<Update[]>
  send(...args: Calls['send']['args']): Promise<Sent>
  messages(conversationId: string): Promise<Calls['messages']['result']>
  message(messageId: string): Promise<Calls['message']['result']>
  notices(conversationId: string): Promise<Calls['notices']['result']>
  refreshKeyPackages(): Promise<void>
  signOut(): Promise<void>
  safetyNumber(conversationId: string, user: string): Promise<Calls['safetyNumber']['result']>
  verify(conversationId: string, user: string): Promise<void>
  unverify(user: string): Promise<void>
  trust(conversationId: string, user: string): Promise<Calls['trust']['result']>
  hasAccountKey(user: string): Promise<boolean>
  callKey(conversationId: string): Promise<CallKey | null>
  backupStatus(): Promise<BackupStatus>
  enableBackup(): Promise<string>
  newRecoveryKey(): Promise<string>
  openBackup(recoveryKey: string): Promise<StoredMessage[]>
  disableBackup(): Promise<void>
  /** Uploads some of what is queued for the backup: how many records are left. */
  backUp(): Promise<number>
}

export interface Channel {
  postMessage(message: BetweenTabs): void
  /** `heard` gets what the other tabs post (never this tab's own messages). */
  listen(heard: (message: BetweenTabs) => void): void
  close(): void
}

export interface HostDeps {
  /** Opens the account's device from this browser's store (or makes a new one). */
  openEngine(userId: string): Promise<EngineLike>
  /** Erases the account's store without an engine (signing out when it could not open). */
  eraseStore(userId: string): Promise<void>
  channel: Channel
  /**
   * Asks for the lock and, once it is granted, keeps it until the promise `held` returns
   * settles. Rejects if `signal` aborts first.
   */
  lock(name: string, signal: AbortSignal, held: () => Promise<void>): Promise<unknown>
  toPage(message: ToPage): void
}

interface Waiting {
  op: Op
  args: unknown[]
  settle(answer: Answer): void
}

const INTERRUPTED: Failure = { code: 'Interrupted', message: 'the tab that had the encryption engine closed' }
const CLOSED: Failure = { code: 'Closed', message: 'this account signed out' }

export const lockName = (userId: string) => `dissonance-e2ee:${userId}`

export class Host {
  /** This tab, to the others. */
  private readonly tab = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`
  private leading = false
  /** The tab that has the engine, as far as this one knows. */
  private leader: string | undefined
  private closed = false
  /** Signing out: nothing else is started. */
  private leaving = false
  /** Why this browser cannot run the engine at all, when it cannot. */
  private broken: Failure | undefined
  private engine: Promise<EngineLike> | undefined
  /** Asked before anyone was known to have the engine. */
  private queue: Waiting[] = []
  /** Asked of the tab that has the engine, not answered yet. */
  private asked = new Map<string, Waiting>()
  private count = 0
  private readonly giveUp = new AbortController()
  private release: () => void = () => {}

  /**
   * `linger`: how long the tab that signed out keeps the lock afterwards, in milliseconds,
   * so the other tabs hear of the sign-out before one of them is handed the lock. A tab
   * that gets it too early would only open a device the server is about to forget.
   */
  constructor(
    private readonly userId: string,
    private readonly deps: HostDeps,
    private readonly linger = 1000,
  ) {}

  start() {
    this.deps.channel.listen((message) => this.heard(message))
    this.deps
      .lock(lockName(this.userId), this.giveUp.signal, () => this.lead())
      .catch((thrown) => {
        // Given up on purpose (signed out) is fine. Anything else: this browser has no
        // way to keep the engine to one tab, so it does not run it.
        if (!this.closed) this.breakDown(failureOf(thrown))
      })
    this.deps.channel.postMessage({ type: 'hello' })
  }

  /** What the page sent. */
  handle(message: FromPage) {
    if (message.type !== 'call') return
    const { id } = message
    this.call(message.op, message.args, (answer) => this.deps.toPage({ type: 'answer', id, ...answer }))
  }

  private call(op: Op, args: unknown[], settle: (answer: Answer) => void) {
    const waiting: Waiting = { op, args, settle }
    if (this.closed || this.leaving) settle({ error: CLOSED })
    else if (this.broken) settle({ error: this.broken })
    else if (this.leading) void this.run(op, args).then(settle)
    else if (this.leader) this.ask(waiting)
    else this.queue.push(waiting)
  }

  private ask(waiting: Waiting) {
    const id = `${this.tab}:${++this.count}`
    this.asked.set(id, waiting)
    this.deps.channel.postMessage({ type: 'request', id, op: waiting.op, args: waiting.args })
  }

  // -- the tab with the engine ----------------------------------------------------------

  /** The lock is this tab's, until the promise returned here settles. */
  private lead(): Promise<void> {
    if (this.closed) return Promise.resolve()
    this.leading = true
    this.leader = this.tab
    this.deps.channel.postMessage({ type: 'leader', tab: this.tab })
    this.takeOver()
    return new Promise((resolve) => {
      this.release = resolve
    })
  }

  /** What this tab had asked of the one before it, and what was waiting for anyone. */
  private takeOver() {
    const lost = [...this.asked.values()]
    const leaving = lost.find((one) => one.op === 'signOut')
    if (leaving) {
      // This tab had asked for the sign-out, and got the lock in the middle of it: it
      // finishes it, and nothing else it was waiting for will happen.
      this.asked.clear()
      void this.run('signOut', []).then((answer) => {
        for (const one of lost) one.settle(one.op === 'signOut' ? answer : { error: CLOSED })
      })
      return
    }
    const waiting = this.queue
    this.asked.clear()
    this.queue = []
    for (const one of lost) {
      if (REPEATABLE.has(one.op)) void this.run(one.op, one.args).then(one.settle)
      else one.settle({ error: INTERRUPTED })
    }
    for (const one of waiting) void this.run(one.op, one.args).then(one.settle)
  }

  private opened(): Promise<EngineLike> {
    if (!this.engine) {
      const opening = this.deps.openEngine(this.userId)
      this.engine = opening
      // What an earlier page left queued for the backup goes up now.
      void opening.then((engine) => this.drain(engine), () => undefined)
      // A failure is not kept: the next call tries again (the network may be back).
      opening.catch(() => {
        if (this.engine === opening) this.engine = undefined
      })
    }
    return this.engine
  }

  private async run(op: Op, args: unknown[]): Promise<Answer> {
    try {
      if (op === 'signOut') {
        await this.signOut()
        return { ok: undefined }
      }
      const engine = await this.opened()
      switch (op) {
        case 'open':
          return { ok: { deviceId: engine.deviceId } }
        case 'enable':
          return { ok: this.tell(args[0] as string, await engine.enable(args[0] as string, args[1] === true)) }
        case 'check':
          return { ok: this.tell(args[0] as string, await engine.check(args[0] as string)) }
        case 'sync':
          return { ok: this.tell(args[0] as string, await engine.sync(args[0] as string)) }
        case 'ingest':
          return { ok: this.tell(args[0] as string, await engine.ingest(args[0] as string, args[1])) }
        case 'send': {
          const sent = await engine.send(...(args as Calls['send']['args']))
          this.tell(args[0] as string, sent.updates)
          return { ok: sent }
        }
        case 'messages':
          return { ok: await engine.messages(args[0] as string) }
        case 'message':
          return { ok: await engine.message(args[0] as string) }
        case 'notices':
          return { ok: await engine.notices(args[0] as string) }
        case 'refreshKeyPackages':
          return { ok: await engine.refreshKeyPackages() }
        case 'safetyNumber':
          return { ok: await engine.safetyNumber(args[0] as string, args[1] as string) }
        case 'verify':
          return { ok: await engine.verify(args[0] as string, args[1] as string) }
        case 'unverify':
          return { ok: await engine.unverify(args[0] as string) }
        case 'trust':
          return { ok: await engine.trust(args[0] as string, args[1] as string) }
        case 'callKey':
          return { ok: await engine.callKey(args[0] as string) }
        case 'hasAccountKey':
          return { ok: await engine.hasAccountKey(args[0] as string) }
        case 'backupStatus':
          return { ok: await engine.backupStatus() }
        case 'enableBackup': {
          const key = await engine.enableBackup()
          void this.drain(engine)
          return { ok: key }
        }
        case 'newRecoveryKey':
          return { ok: await engine.newRecoveryKey() }
        case 'openBackup': {
          const restored = await engine.openBackup(args[0] as string)
          // Conversations open in any tab show what came back at once.
          const byConversation = new Map<string, Update[]>()
          for (const message of restored) {
            const updates = byConversation.get(message.conversationId) ?? []
            updates.push({ kind: 'message', message })
            byConversation.set(message.conversationId, updates)
          }
          for (const [conversationId, updates] of byConversation) this.tell(conversationId, updates)
          void this.drain(engine)
          return { ok: restored.length }
        }
        case 'disableBackup':
          return { ok: await engine.disableBackup() }
      }
    } catch (thrown) {
      return { error: failureOf(thrown) }
    }
  }

  /**
   * Uploads what is queued for the backup, a few batches at a time, until nothing is
   * left. Other calls take their turn in between (the engine runs one at a time). Stops at
   * the first failure: the engine tries again after its next read or send.
   */
  private async drain(engine: EngineLike) {
    if (this.draining) return
    this.draining = true
    try {
      while ((await engine.backUp()) > 0) {
        // Keep going.
      }
    } catch {
      // Queued records stay queued.
    } finally {
      this.draining = false
    }
  }
  private draining = false

  /** What changed goes to every tab: this one's page, and the others through the channel. */
  private tell(conversationId: string, updates: Update[]): Update[] {
    if (updates.length > 0) {
      this.deps.toPage({ type: 'updates', conversationId, updates })
      this.deps.channel.postMessage({ type: 'updates', conversationId, updates })
    }
    return updates
  }

  private async signOut() {
    // An engine that is not open is not opened for this: the server forgets the device
    // when the session ends, and what is left to do here is erasing the store. (This is
    // also what a tab does when it is handed the lock in the middle of a sign-out.)
    this.leaving = true
    const engine = this.engine ? await this.engine.catch(() => undefined) : undefined
    try {
      if (engine) await engine.signOut()
      else await this.deps.eraseStore(this.userId)
    } finally {
      this.deps.channel.postMessage({ type: 'closed' })
      this.stop()
    }
  }

  // -- every tab ------------------------------------------------------------------------

  private heard(message: BetweenTabs) {
    if (this.closed) return
    switch (message.type) {
      case 'hello':
        if (this.leading) this.deps.channel.postMessage({ type: 'leader', tab: this.tab })
        break
      case 'leader':
        this.follow(message.tab)
        break
      case 'request':
        if (this.leading && !this.leaving) {
          const { id } = message
          void this.run(message.op, message.args).then((answer) => {
            // The answer to a sign-out is its "closed", which already went out.
            if (!this.closed) this.deps.channel.postMessage({ type: 'response', id, ...answer })
          })
        }
        break
      case 'response': {
        const waiting = this.asked.get(message.id)
        if (waiting) {
          this.asked.delete(message.id)
          waiting.settle('error' in message ? { error: message.error } : { ok: message.ok })
        }
        break
      }
      case 'updates':
        this.deps.toPage({ type: 'updates', conversationId: message.conversationId, updates: message.updates })
        break
      case 'closed': {
        // Whoever asked for the sign-out is answered by it; everyone else is told why.
        const asked = [...this.asked.values()]
        this.asked.clear()
        for (const one of asked) one.settle(one.op === 'signOut' ? { ok: undefined } : { error: CLOSED })
        this.stop()
        break
      }
    }
  }

  private follow(tab: string) {
    if (this.leading || this.leader === tab) return
    const changed = this.leader !== undefined
    this.leader = tab
    if (changed) {
      // The tab these were asked of is gone, and so are its answers.
      const lost = [...this.asked.values()]
      this.asked.clear()
      for (const one of lost) {
        if (REPEATABLE.has(one.op)) this.ask(one)
        else one.settle({ error: INTERRUPTED })
      }
    }
    const waiting = this.queue
    this.queue = []
    for (const one of waiting) this.ask(one)
  }

  private breakDown(failure: Failure) {
    this.broken = failure
    for (const one of [...this.asked.values(), ...this.queue]) one.settle({ error: failure })
    this.asked.clear()
    this.queue = []
  }

  /** Signed out: nothing more is answered, and the lock goes back. */
  private stop() {
    const led = this.leading
    this.closed = true
    this.leading = false
    for (const one of [...this.asked.values(), ...this.queue]) one.settle({ error: CLOSED })
    this.asked.clear()
    this.queue = []
    this.giveUp.abort()
    this.deps.channel.close()
    if (led) setTimeout(this.release, this.linger)
    else this.release()
  }
}
