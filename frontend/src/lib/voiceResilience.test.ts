import { describe, it, expect, vi } from 'vitest'
import { DisconnectReason } from 'livekit-client'
import {
  APP_RECONNECT_WINDOW_MS,
  createReconnectPolicy,
  isAndroidApp,
  keepCallOnPageFreeze,
  rejoinDelayMs,
  shouldAutoRejoin,
} from './voiceResilience'

const android = { Capacitor: { isNativePlatform: () => true, getPlatform: () => 'android' } }

describe('isAndroidApp', () => {
  it('is true only inside the Capacitor Android app', () => {
    expect(isAndroidApp(android)).toBe(true)
    expect(isAndroidApp({})).toBe(false)
    expect(isAndroidApp({ Capacitor: { isNativePlatform: () => true, getPlatform: () => 'ios' } })).toBe(false)
    expect(isAndroidApp({ Capacitor: { isNativePlatform: () => false, getPlatform: () => 'web' } })).toBe(false)
  })
})

describe('reconnect policy', () => {
  it('keeps trying well past the ten attempts of the default policy', () => {
    const policy = createReconnectPolicy(APP_RECONNECT_WINDOW_MS)
    for (const retryCount of [0, 1, 5, 10, 30, 60]) {
      const delay = policy.nextRetryDelayInMs({ retryCount, elapsedMs: 60_000 })
      expect(delay).not.toBeNull()
      expect(delay).toBeLessThanOrEqual(10_500)
    }
  })

  it('retries at once after a brief drop, and waits longer after repeated failures', () => {
    const policy = createReconnectPolicy(APP_RECONNECT_WINDOW_MS)
    expect(policy.nextRetryDelayInMs({ retryCount: 0, elapsedMs: 0 })).toBeLessThan(500)
    expect(policy.nextRetryDelayInMs({ retryCount: 8, elapsedMs: 40_000 })).toBeGreaterThan(3000)
  })

  it('gives up once the window is over', () => {
    const policy = createReconnectPolicy(APP_RECONNECT_WINDOW_MS)
    expect(policy.nextRetryDelayInMs({ retryCount: 3, elapsedMs: APP_RECONNECT_WINDOW_MS })).toBeNull()
  })
})

describe('shouldAutoRejoin', () => {
  it('re-joins after drops that were not the user’s choice', () => {
    for (const reason of [undefined, DisconnectReason.UNKNOWN_REASON, DisconnectReason.SIGNAL_CLOSE, DisconnectReason.CONNECTION_TIMEOUT, DisconnectReason.MEDIA_FAILURE, DisconnectReason.STATE_MISMATCH]) {
      expect(shouldAutoRejoin(reason)).toBe(true)
    }
  })

  it('does not fight the user or the server', () => {
    for (const reason of [DisconnectReason.CLIENT_INITIATED, DisconnectReason.DUPLICATE_IDENTITY, DisconnectReason.PARTICIPANT_REMOVED, DisconnectReason.ROOM_DELETED, DisconnectReason.ROOM_CLOSED]) {
      expect(shouldAutoRejoin(reason)).toBe(false)
    }
  })
})

describe('rejoinDelayMs', () => {
  it('grows by a second per attempt up to five', () => {
    expect([1, 2, 3, 10].map(rejoinDelayMs)).toEqual([1000, 2000, 3000, 5000])
  })
})

describe('keepCallOnPageFreeze', () => {
  it('stops the freeze event from reaching other listeners in the Android app', () => {
    const win = Object.assign(new EventTarget(), android) as unknown as Window
    const livekit = vi.fn()
    const release = keepCallOnPageFreeze(win)
    win.addEventListener('freeze', livekit)

    win.dispatchEvent(new Event('freeze'))
    expect(livekit).not.toHaveBeenCalled()

    release()
    win.dispatchEvent(new Event('freeze'))
    expect(livekit).toHaveBeenCalledTimes(1)
  })

  it('does nothing in the browser or the desktop app', () => {
    const win = new EventTarget() as unknown as Window
    const livekit = vi.fn()
    keepCallOnPageFreeze(win)
    win.addEventListener('freeze', livekit)
    win.dispatchEvent(new Event('freeze'))
    expect(livekit).toHaveBeenCalledTimes(1)
  })
})
