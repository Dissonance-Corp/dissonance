import { afterEach, describe, expect, it, vi } from 'vitest'
import { setCastSenderForTests, type CastAdapter, type CastState } from '@/lib/cast'
import { beginCasting, endCasting, isCastingLive, stopCasting, useScreenCastStore } from './screenCastStore'

const CONNECTED: CastState = { status: 'connected', deviceName: 'Sala', volume: null, muted: null, resumed: false }
const READY: CastState = { ...CONNECTED, status: 'ready', deviceName: null }

function fakeAdapter() {
  const listeners = new Set<(s: CastState) => void>()
  const endSession = vi.fn()
  const adapter = {
    subscribe: (l: (s: CastState) => void) => {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    endSession,
  } as unknown as CastAdapter
  return { adapter, endSession, emit: (s: CastState) => listeners.forEach((l) => l(s)), listeners }
}

const CAST = { channelId: 'ch-1', sharerId: 'streamer', deviceName: 'Sala' }

describe('screenCastStore', () => {
  afterEach(() => {
    endCasting()
    setCastSenderForTests(null)
  })

  it('remembers which live is on the TV, and only that one in only that call', () => {
    setCastSenderForTests(fakeAdapter().adapter)
    expect(isCastingLive('ch-1', 'streamer')).toBe(false)

    beginCasting(CAST)

    expect(isCastingLive('ch-1', 'streamer')).toBe(true)
    expect(isCastingLive('ch-1', 'someone-else')).toBe(false)
    expect(isCastingLive('ch-2', 'streamer')).toBe(false)
    expect(isCastingLive(null, 'streamer')).toBe(false)
  })

  it('ends by itself when the TV session ends, and stops listening to the TV', () => {
    const { adapter, emit, listeners } = fakeAdapter()
    setCastSenderForTests(adapter)
    beginCasting(CAST)

    emit(CONNECTED)
    expect(useScreenCastStore.getState().casting).toEqual(CAST)

    emit(READY)
    expect(useScreenCastStore.getState().casting).toBeNull()
    expect(listeners.size).toBe(0)
  })

  it('a new cast replaces the previous one without leaving a listener behind', () => {
    const { adapter, listeners } = fakeAdapter()
    setCastSenderForTests(adapter)
    beginCasting(CAST)
    beginCasting({ ...CAST, sharerId: 'other' })

    expect(listeners.size).toBe(1)
    expect(useScreenCastStore.getState().casting?.sharerId).toBe('other')
  })

  it('stopCasting turns the TV off and ends the cast; it does nothing when not casting', () => {
    const { adapter, endSession } = fakeAdapter()
    setCastSenderForTests(adapter)

    stopCasting()
    expect(endSession).not.toHaveBeenCalled()

    beginCasting(CAST)
    stopCasting()
    expect(endSession).toHaveBeenCalledWith(true)
    expect(useScreenCastStore.getState().casting).toBeNull()
  })
})
