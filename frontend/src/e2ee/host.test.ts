// @vitest-environment node
import { describe, expect, it } from 'vitest'
import { Host, type Channel, type EngineLike, type HostDeps } from './host'
import type { Answer, BetweenTabs, Op, ToPage } from './protocol'
import type { Sent, Update } from './pkg/dissonance_e2ee_wasm'

/** Lets everything that is already on its way arrive. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

const update = (text: string): Update => ({
  kind: 'message',
  message: { messageId: text, conversationId: 'conv', seq: 1, author: 'ana', body: { type: 'text', text, attachments: [], edited: false } },
})

/** A browser: the lock, the channel between tabs, and what each tab's engine was asked. */
class Browser {
  private holder: { release(): void } | undefined
  private waiting: Array<{ grant(): void; signal: AbortSignal }> = []
  private channels = new Set<FakeChannel>()
  engines: FakeEngine[] = []
  erased = 0
  /** What opening the engine does: by default, a new one each time. */
  open: () => Promise<FakeEngine> = async () => new FakeEngine(this)
  locks = true
  /** How long a tab that signed out keeps the lock. */
  linger = 20

  lock(signal: AbortSignal, held: () => Promise<void>): Promise<void> {
    if (!this.locks) return Promise.reject(new TypeError('navigator.locks is undefined'))
    return new Promise((resolve, reject) => {
      const grant = () => {
        const mine = { release: () => {} }
        this.holder = mine
        const done = new Promise<void>((released) => {
          mine.release = released
        })
        void Promise.race([held(), done]).then(() => {
          if (this.holder === mine) this.holder = undefined
          resolve()
          this.next()
        })
      }
      signal.addEventListener('abort', () => {
        this.waiting = this.waiting.filter((one) => one.grant !== grant)
        reject(new DOMException('aborted', 'AbortError'))
      })
      this.waiting.push({ grant, signal })
      void Promise.resolve().then(() => this.next())
    })
  }

  private next() {
    if (this.holder) return
    this.waiting.shift()?.grant()
  }

  /** The browser takes the lock back from a tab that closed. */
  drop() {
    this.holder?.release()
  }

  channel(): FakeChannel {
    const channel = new FakeChannel(this.channels)
    this.channels.add(channel)
    return channel
  }

  tab(userId = 'ana'): Tab {
    return new Tab(this, userId)
  }
}

class FakeChannel implements Channel {
  private heard: (message: BetweenTabs) => void = () => {}
  constructor(private readonly all: Set<FakeChannel>) {}
  listen(heard: (message: BetweenTabs) => void) {
    this.heard = heard
  }
  postMessage(message: BetweenTabs) {
    if (!this.all.has(this)) return
    // Like a BroadcastChannel: to every other one, later, never to itself.
    for (const other of this.all) {
      if (other !== this) setTimeout(() => this.all.has(other) && other.heard(structuredClone(message)), 0)
    }
  }
  close() {
    this.all.delete(this)
  }
}

class FakeEngine implements EngineLike {
  readonly deviceId = 'device-1'
  calls: string[] = []
  signedOut = false
  /** When set, `check` and `send` wait for it. */
  gate: Promise<void> | undefined
  constructor(browser: Browser) {
    browser.engines.push(this)
  }
  private async updates(what: string, conversationId: string): Promise<Update[]> {
    this.calls.push(`${what} ${conversationId}`)
    if (this.gate && what === 'check') await this.gate
    return what === 'sync' ? [] : [update(`${what} ${conversationId}`)]
  }
  enable = (conversationId: string, reset: boolean) => this.updates(reset ? 'reset' : 'enable', conversationId)
  check = (conversationId: string) => this.updates('check', conversationId)
  sync = (conversationId: string) => this.updates('sync', conversationId)
  ingest = (conversationId: string) => this.updates('ingest', conversationId)
  async send(conversationId: string): Promise<Sent> {
    this.calls.push(`send ${conversationId}`)
    if (this.gate) await this.gate
    return { updates: [update('sent')], event: { seq: 2, generation: 0, kind: 'message', epoch: 1 } }
  }
  messages = async () => [{ messageId: 'kept', conversationId: 'conv', seq: 1, author: 'ana', body: { type: 'unreadable' as const } }]
  message = async () => undefined
  notices = async () => []
  refreshKeyPackages = async () => undefined
  async signOut() {
    this.signedOut = true
  }
  safetyNumber = async (conversationId: string, user: string) => {
    this.calls.push(`safetyNumber ${conversationId} ${user}`)
    return { digits: '1'.repeat(60), scannable: new Uint8Array(62) }
  }
  verify = async (conversationId: string, user: string) => void this.calls.push(`verify ${conversationId} ${user}`)
  unverify = async (user: string) => void this.calls.push(`unverify ${user}`)
  trust = async () => 'verified' as const
  hasAccountKey = async (user: string) => user === 'bruno'
  callKey = async (conversationId: string) => (conversationId === 'conv' ? { epoch: 3, index: 3, key: 'a2V5' } : null)
  /** Records queued for the backup, and the uploads made (100 at a time). */
  queued = 0
  uploads = 0
  backupStatus = async () => ({ state: 'on' as const, records: 1, bytes: 256, maxBytes: 1000, pending: this.queued })
  enableBackup = async () => {
    this.calls.push('enableBackup')
    this.queued = 250
    return 'KEY'
  }
  newRecoveryKey = async () => 'NEW KEY'
  openBackup = async (key: string) => {
    this.calls.push(`openBackup ${key}`)
    this.queued = 1
    const messageOf = (text: string) => {
      const shown = update(text)
      if (shown.kind !== 'message') throw new Error('a message')
      return shown.message
    }
    return [messageOf('restored 1'), messageOf('restored 2'), { ...messageOf('restored 3'), conversationId: 'other' }]
  }
  disableBackup = async () => void this.calls.push('disableBackup')
  backUp = async () => {
    this.uploads += 1
    this.queued = Math.max(0, this.queued - 100)
    return this.queued
  }
}

class Tab {
  readonly page: ToPage[] = []
  private readonly channel: FakeChannel
  private readonly host: Host
  private readonly answers = new Map<number, (answer: Answer) => void>()
  private count = 0

  constructor(
    private readonly browser: Browser,
    userId: string,
  ) {
    this.channel = browser.channel()
    const deps: HostDeps = {
      openEngine: () => browser.open(),
      eraseStore: async () => {
        browser.erased += 1
      },
      channel: this.channel,
      lock: (_name, signal, held) => browser.lock(signal, held),
      toPage: (message) => {
        this.page.push(message)
        if (message.type === 'answer') this.answers.get(message.id)?.('error' in message ? { error: message.error } : { ok: message.ok })
      },
    }
    this.host = new Host(userId, deps, browser.linger)
    this.host.start()
  }

  call(op: Op, ...args: unknown[]): Promise<Answer> {
    const id = ++this.count
    const answered = new Promise<Answer>((resolve) => this.answers.set(id, resolve))
    this.host.handle({ type: 'call', id, op, args })
    return answered
  }

  get updates(): string[] {
    return this.page.flatMap((m) => (m.type === 'updates' ? m.updates.map((u) => (u.kind === 'message' ? u.message.messageId : 'notice')) : []))
  }

  /** The person closes the tab: its worker is gone, and the browser frees its lock. */
  close() {
    this.channel.close()
    this.browser.drop()
  }
}

describe('one encryption engine for all the tabs of an account', () => {
  it('opens the engine in a lone tab and tells its page what changed', async () => {
    const browser = new Browser()
    const tab = browser.tab()
    // Asked before the lock was granted: answered once it is.
    expect(await tab.call('open')).toMatchObject({ ok: { deviceId: 'device-1' } })
    expect(await tab.call('check', 'conv')).toMatchObject({ ok: [{ kind: 'message' }] })
    expect(await tab.call('sync', 'conv')).toMatchObject({ ok: [] })
    expect(browser.engines).toHaveLength(1)
    expect(browser.engines[0].calls).toEqual(['check conv', 'sync conv'])
    // Nothing changed in the sync, so the page was told once.
    expect(tab.updates).toEqual(['check conv'])
  })

  it('answers a second tab from the first, and tells both what changed', async () => {
    const browser = new Browser()
    const [first, second] = [browser.tab(), browser.tab()]
    expect(await second.call('open')).toMatchObject({ ok: { deviceId: 'device-1' } })
    expect(await second.call('send', 'conv', { type: 'text', text: 'oi' })).toMatchObject({ ok: { event: { seq: 2 } } })
    expect(await first.call('enable', 'conv', false)).toMatchObject({ ok: [{ kind: 'message' }] })
    await settle()
    expect(browser.engines).toHaveLength(1)
    expect(browser.engines[0].calls).toEqual(['send conv', 'enable conv'])
    expect(first.updates).toEqual(['sent', 'enable conv'])
    expect(second.updates).toEqual(['sent', 'enable conv'])
    expect(await second.call('messages', 'conv')).toMatchObject({ ok: [{ messageId: 'kept' }] })
  })

  it('hands the engine to another tab when the one that had it closes', async () => {
    const browser = new Browser()
    const [first, second] = [browser.tab(), browser.tab()]
    await second.call('open')
    // The first tab's engine never answers these: the tab closes first.
    browser.engines[0].gate = new Promise(() => {})
    const reading = second.call('check', 'conv')
    const sending = second.call('send', 'conv', { type: 'text', text: 'oi' })
    await settle()
    first.close()

    // What does no harm to ask twice is asked again; a message is not sent twice.
    expect(await sending).toEqual({ error: { code: 'Interrupted', message: expect.any(String) } })
    expect(await reading).toMatchObject({ ok: [{ kind: 'message' }] })
    expect(browser.engines).toHaveLength(2)
    expect(browser.engines[1].calls).toEqual(['check conv'])
    expect(await second.call('send', 'conv', { type: 'text', text: 'de novo' })).toMatchObject({ ok: { updates: [{}] } })

    // A third tab finds the second.
    const third = browser.tab()
    expect(await third.call('sync', 'conv')).toEqual({ ok: [] })
    expect(browser.engines).toHaveLength(2)
  })

  it('reports why the engine did not open, and tries again on the next call', async () => {
    const browser = new Browser()
    const opening = browser.open
    let attempts = 0
    browser.open = () => {
      attempts += 1
      if (attempts === 1) return Promise.reject(Object.assign(new Error('this server has no end-to-end encryption'), { code: 'Unsupported' }))
      if (attempts === 2) return Promise.reject(new TypeError('indexedDB is not defined'))
      return opening()
    }
    const [first, second] = [browser.tab(), browser.tab()]
    expect(await second.call('open')).toEqual({ error: { code: 'Unsupported', message: 'this server has no end-to-end encryption' } })
    expect(await first.call('check', 'conv')).toEqual({ error: { code: 'Unavailable', message: 'indexedDB is not defined' } })
    expect(await second.call('open')).toMatchObject({ ok: { deviceId: 'device-1' } })
    expect(attempts).toBe(3)
  })

  it('signs every tab out, whichever one asked', async () => {
    const browser = new Browser()
    const [first, second] = [browser.tab(), browser.tab()]
    await second.call('open')
    const reading = second.call('messages', 'conv')
    expect(await second.call('signOut')).toEqual({ ok: undefined })
    await reading
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(browser.engines[0].signedOut).toBe(true)
    for (const tab of [first, second]) {
      expect(await tab.call('check', 'conv')).toEqual({ error: { code: 'Closed', message: expect.any(String) } })
    }
    // Nobody opens another engine behind the sign-out, even the tab that was handed the
    // lock before it heard of it.
    expect(browser.engines).toHaveLength(1)
  })

  it('finishes a sign-out it asked for when it is handed the lock in the middle of it', async () => {
    const browser = new Browser()
    // The tab with the engine lets go of the lock at once: the other gets it before it
    // hears that the account signed out.
    browser.linger = 0
    const [first, second] = [browser.tab(), browser.tab()]
    await second.call('open')
    const reading = second.call('check', 'conv')
    browser.engines[0].gate = new Promise(() => {})
    await settle()
    const leaving = second.call('signOut')
    first.close()
    expect(await leaving).toEqual({ ok: undefined })
    expect(await reading).toMatchObject({ error: { code: 'Closed' } })
    expect(browser.erased).toBe(1)
    expect(browser.engines).toHaveLength(1)
    expect(await second.call('open')).toMatchObject({ error: { code: 'Closed' } })
  })

  it('erases the store on signing out when the engine is not open', async () => {
    const browser = new Browser()
    browser.open = () => Promise.reject(Object.assign(new Error('no network'), { code: 'Server' }))
    const tab = browser.tab()
    expect(await tab.call('open')).toMatchObject({ error: { code: 'Server' } })
    expect(await tab.call('signOut')).toEqual({ ok: undefined })
    expect(browser.erased).toBe(1)
    expect(await tab.call('open')).toMatchObject({ error: { code: 'Closed' } })
  })

  it('does not run the engine in a browser that cannot keep it to one tab', async () => {
    const browser = new Browser()
    browser.locks = false
    const tab = browser.tab()
    expect(await tab.call('open')).toEqual({ error: { code: 'Unavailable', message: 'navigator.locks is undefined' } })
    expect(await tab.call('check', 'conv')).toMatchObject({ error: { code: 'Unavailable' } })
    expect(browser.engines).toHaveLength(0)
  })

  it('keeps accounts apart', async () => {
    // Two accounts in one browser never share a channel or a lock: worker.ts names both
    // after the account. Here each gets a browser of its own, as that amounts to.
    const [anas, brunos] = [new Browser(), new Browser()]
    await anas.tab('ana').call('open')
    await brunos.tab('bruno').call('open')
    expect([anas.engines.length, brunos.engines.length]).toEqual([1, 1])
  })

  it('passes the safety number calls to the engine, from any tab', async () => {
    const browser = new Browser()
    const [first, second] = [browser.tab(), browser.tab()]
    await first.call('open')
    expect(await second.call('safetyNumber', 'conv', 'bruno')).toMatchObject({ ok: { digits: '1'.repeat(60) } })
    expect(await second.call('verify', 'conv', 'bruno')).toEqual({ ok: undefined })
    expect(await first.call('trust', 'conv', 'bruno')).toEqual({ ok: 'verified' })
    expect(await first.call('unverify', 'bruno')).toEqual({ ok: undefined })
    expect(browser.engines[0].calls).toEqual(['safetyNumber conv bruno', 'verify conv bruno', 'unverify bruno'])
  })

  it('turns the backup on from any tab and uploads everything queued, a part at a time', async () => {
    const browser = new Browser()
    const [first, second] = [browser.tab(), browser.tab()]
    await first.call('open')
    expect(await second.call('enableBackup')).toEqual({ ok: 'KEY' })
    const engine = browser.engines[0]
    while (engine.queued > 0) await settle()
    // Once when it opened (nothing queued), then three parts of 100.
    expect(engine.uploads).toBe(4)
    expect(await second.call('backupStatus')).toMatchObject({ ok: { state: 'on', pending: 0 } })
    expect(await first.call('disableBackup')).toEqual({ ok: undefined })
    expect(engine.calls).toEqual(['enableBackup', 'disableBackup'])
  })

  it('shows what a restore brought back in every tab, by conversation', async () => {
    const browser = new Browser()
    const [first, second] = [browser.tab(), browser.tab()]
    await first.call('open')
    expect(await second.call('openBackup', 'abcd')).toEqual({ ok: 3 })
    await settle()
    for (const tab of [first, second]) expect(tab.updates).toEqual(['restored 1', 'restored 2', 'restored 3'])
    const conversations = first.page.flatMap((m) => (m.type === 'updates' ? [m.conversationId] : []))
    expect(conversations).toEqual(['conv', 'other'])
    expect(await first.call('newRecoveryKey')).toEqual({ ok: 'NEW KEY' })
  })
})
