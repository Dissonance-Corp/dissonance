import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { PROBE_TIMEOUT_MS, probeSocket, reviveSocketIfDead } from './socketHealth'

type PingCb = (latency: number) => void

function fakeSocket(behaviour: 'answers' | 'silent' | 'closed') {
  return {
    ping: vi.fn((cb: PingCb) => {
      if (behaviour === 'closed') return false
      if (behaviour === 'answers') cb(12)
      return true
    }),
    disconnect: vi.fn(),
    connect: vi.fn(),
  }
}

describe('socket health', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('is alive when the server answers the ping', async () => {
    await expect(probeSocket(fakeSocket('answers'))).resolves.toBe(true)
  })

  it('is dead when the ping gets no answer in time', async () => {
    const result = probeSocket(fakeSocket('silent'))
    await vi.advanceTimersByTimeAsync(PROBE_TIMEOUT_MS)
    await expect(result).resolves.toBe(false)
  })

  it('is dead at once when the socket is not open', async () => {
    await expect(probeSocket(fakeSocket('closed'))).resolves.toBe(false)
  })

  it('leaves a healthy socket alone', async () => {
    const socket = fakeSocket('answers')
    await expect(reviveSocketIfDead(socket)).resolves.toBe(false)
    expect(socket.disconnect).not.toHaveBeenCalled()
    expect(socket.connect).not.toHaveBeenCalled()
  })

  it('closes the dead connection before opening a new one', async () => {
    const socket = fakeSocket('silent')
    const order: string[] = []
    socket.disconnect.mockImplementation(() => order.push('disconnect'))
    socket.connect.mockImplementation(() => order.push('connect'))

    const result = reviveSocketIfDead(socket)
    await vi.advanceTimersByTimeAsync(PROBE_TIMEOUT_MS)

    await expect(result).resolves.toBe(true)
    expect(order).toEqual(['disconnect', 'connect'])
  })
})
