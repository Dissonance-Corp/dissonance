/**
 * A stand-in for the Phoenix socket in hook tests: records what the hook joins and pushes,
 * and lets the test play the server (reply to a join or a push, send an event).
 *
 *   vi.mock('@/lib/socket', () => ({ getSocket: () => fakeSocket }))
 *   const ch = fakeSocket.channels['channel:c1']
 *   act(() => ch.joinPush.reply('ok', {}))
 *   act(() => ch.emit('new_message', {...}))
 *   ch.pushes.find((p) => p.event === 'new_message')!.reply('ok', { id: 'm9' })
 */

type Callback = (payload: unknown) => void

export class FakePush {
  private callbacks: Record<string, Callback[]> = {}
  constructor(
    public event: string,
    public payload: unknown
  ) {}

  receive(status: string, cb: Callback) {
    ;(this.callbacks[status] ??= []).push(cb)
    return this
  }

  /** The server answers: 'ok', 'error' or 'timeout'. */
  reply(status: string, response: unknown = {}) {
    for (const cb of this.callbacks[status] ?? []) cb(response)
  }
}

export class FakeChannel {
  handlers: Record<string, Callback[]> = {}
  pushes: FakePush[] = []
  joinPush = new FakePush('phx_join', {})
  joined = false
  left = false

  constructor(
    public topic: string,
    public params: unknown
  ) {}

  join() {
    this.joined = true
    return this.joinPush
  }

  leave() {
    this.left = true
    return new FakePush('phx_leave', {})
  }

  on(event: string, cb: Callback) {
    ;(this.handlers[event] ??= []).push(cb)
    return this.handlers[event].length
  }

  off(event: string) {
    delete this.handlers[event]
  }

  push(event: string, payload: unknown) {
    const push = new FakePush(event, payload)
    this.pushes.push(push)
    return push
  }

  /** The server sends `event` on this topic. */
  emit(event: string, payload: unknown) {
    for (const cb of this.handlers[event] ?? []) cb(payload)
  }
}

export const fakeSocket = {
  channels: {} as Record<string, FakeChannel>,
  connected: false,
  connect() {
    this.connected = true
  },
  disconnect() {
    this.connected = false
  },
  channel(topic: string, params: unknown = {}) {
    const ch = new FakeChannel(topic, params)
    this.channels[topic] = ch
    return ch
  },
  onOpen() {},
  onClose() {},
  onError() {},
}

export function resetFakeSocket() {
  fakeSocket.channels = {}
  fakeSocket.connected = false
}
