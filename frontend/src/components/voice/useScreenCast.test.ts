import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, renderHook, waitFor } from '@testing-library/react'
import { useScreenCast } from './useScreenCast'
import { setCastSenderForTests, CastError, type CastAdapter, type CastState } from '@/lib/cast'
import { toast } from '@/stores/toastStore'
import { endCasting, useScreenCastStore } from '@/stores/screenCastStore'

vi.mock('@/lib/cast', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/cast')>()),
  canTryCast: () => true,
}))
vi.mock('@/stores/toastStore', () => ({ toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() } }))

const DISCONNECTED: CastState = { status: 'ready', deviceName: null, volume: null, muted: null, resumed: false }
const CONNECTED: CastState = { ...DISCONNECTED, status: 'connected', deviceName: 'Sala' }

function fakeAdapter(initial: CastState = DISCONNECTED, supported = true) {
  let state = initial
  const listeners = new Set<(s: CastState) => void>()
  const adapter = {
    initialize: vi.fn(async () => supported),
    getState: () => state,
    subscribe: (l: (s: CastState) => void) => {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    requestSession: vi.fn(async () => {
      state = CONNECTED
      listeners.forEach((l) => l(state))
      return state
    }),
    sendScreenCast: vi.fn(async (_token: string) => undefined),
    setVolume: vi.fn(),
    setMuted: vi.fn(),
    endSession: vi.fn(() => {
      state = DISCONNECTED
      listeners.forEach((l) => l(state))
    }),
  }
  return { adapter: adapter as unknown as CastAdapter, mocks: adapter, emit: (s: CastState) => ((state = s), listeners.forEach((l) => l(s))) }
}

function respond(responses: Record<string, { ok: boolean; body?: unknown }>) {
  return vi.fn(async (url: string) => {
    const r = responses[url] ?? { ok: false }
    return { ok: r.ok, json: async () => r.body } as Response
  })
}

const CONFIG = '/api/screen-cast/config'
const LAUNCH = '/api/channels/ch-1/screen-cast/launch'
const ENABLED = { ok: true, body: { data: { enabled: true, applicationId: 'APP1' } } }

describe('useScreenCast', () => {
  beforeEach(() => {
    vi.mocked(toast.error).mockClear()
    vi.spyOn(console, 'error').mockImplementation(() => undefined)
  })
  afterEach(() => {
    endCasting()
    setCastSenderForTests(null)
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
  })

  it('does nothing, and asks the server for nothing, while there is no live to cast', () => {
    const { adapter, mocks } = fakeAdapter()
    setCastSenderForTests(adapter)
    const fetchMock = respond({ [CONFIG]: ENABLED })
    vi.stubGlobal('fetch', fetchMock)

    const { result } = renderHook(() => useScreenCast('ch-1', false))

    expect(result.current.available).toBe(false)
    expect(fetchMock).not.toHaveBeenCalled()
    expect(mocks.initialize).not.toHaveBeenCalled()
  })

  it('becomes available once the server enables Cast and the SDK supports this browser', async () => {
    const { adapter, mocks } = fakeAdapter()
    setCastSenderForTests(adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: ENABLED }))

    const { result } = renderHook(() => useScreenCast('ch-1', true))

    await waitFor(() => expect(result.current.available).toBe(true))
    expect(mocks.initialize).toHaveBeenCalledWith('APP1')
  })

  it('stays unavailable when the server has Cast off, fails, or the browser cannot cast', async () => {
    const off = fakeAdapter()
    setCastSenderForTests(off.adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: { ok: true, body: { data: { enabled: false } } } }))
    const a = renderHook(() => useScreenCast('ch-1', true))
    await new Promise((r) => setTimeout(r, 10))
    expect(a.result.current.available).toBe(false)
    expect(off.mocks.initialize).not.toHaveBeenCalled()

    vi.stubGlobal('fetch', vi.fn(async () => Promise.reject(new Error('offline'))))
    const b = renderHook(() => useScreenCast('ch-1', true))
    await new Promise((r) => setTimeout(r, 10))
    expect(b.result.current.available).toBe(false)

    const unsupported = fakeAdapter(DISCONNECTED, false)
    setCastSenderForTests(unsupported.adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: ENABLED }))
    const c = renderHook(() => useScreenCast('ch-1', true))
    await waitFor(() => expect(unsupported.mocks.initialize).toHaveBeenCalled())
    expect(c.result.current.available).toBe(false)
  })

  it('opens the picker, then hands the launch token to the TV', async () => {
    const { adapter, mocks } = fakeAdapter()
    setCastSenderForTests(adapter)
    const fetchMock = respond({ [CONFIG]: ENABLED, [LAUNCH]: { ok: true, body: { data: { launchToken: 'tok' } } } })
    vi.stubGlobal('fetch', fetchMock)
    const { result } = renderHook(() => useScreenCast('ch-1', true))
    await waitFor(() => expect(result.current.available).toBe(true))

    await act(() => result.current.start('streamer'))

    expect(mocks.requestSession).toHaveBeenCalledTimes(1)
    expect(mocks.sendScreenCast).toHaveBeenCalledWith('tok')
    expect(fetchMock).toHaveBeenCalledWith(
      LAUNCH,
      expect.objectContaining({ method: 'POST', credentials: 'include', body: JSON.stringify({ sharer: 'streamer' }) })
    )
    expect(result.current.casting).toBe(true)
    expect(result.current.castingSharerId).toBe('streamer')
    expect(result.current.deviceName).toBe('Sala')
  })

  it('knows the cast only in the call it was started from', async () => {
    const { adapter } = fakeAdapter(CONNECTED)
    setCastSenderForTests(adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: ENABLED, [LAUNCH]: { ok: true, body: { data: { launchToken: 'tok' } } } }))
    const here = renderHook(() => useScreenCast('ch-1', true))
    await waitFor(() => expect(here.result.current.available).toBe(true))
    await act(() => here.result.current.start('streamer'))

    const elsewhere = renderHook(() => useScreenCast('ch-2', true))
    expect(here.result.current.casting).toBe(true)
    expect(elsewhere.result.current.casting).toBe(false)
    expect(elsewhere.result.current.castingSharerId).toBeNull()
  })

  it('does not open the picker again when a TV is already connected', async () => {
    const { adapter, mocks } = fakeAdapter(CONNECTED)
    setCastSenderForTests(adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: ENABLED, [LAUNCH]: { ok: true, body: { data: { launchToken: 'tok' } } } }))
    const { result } = renderHook(() => useScreenCast('ch-1', true))
    await waitFor(() => expect(result.current.available).toBe(true))

    await act(() => result.current.start('streamer'))

    expect(mocks.requestSession).not.toHaveBeenCalled()
    expect(mocks.sendScreenCast).toHaveBeenCalledWith('tok')
  })

  it('stays quiet when the user closes the picker', async () => {
    const { adapter, mocks } = fakeAdapter()
    mocks.requestSession.mockRejectedValueOnce(new CastError('cancelled'))
    setCastSenderForTests(adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: ENABLED }))
    const { result } = renderHook(() => useScreenCast('ch-1', true))
    await waitFor(() => expect(result.current.available).toBe(true))

    await act(() => result.current.start('streamer'))

    expect(toast.error).not.toHaveBeenCalled()
    expect(result.current.casting).toBe(false)
    expect(result.current.busy).toBe(false)
  })

  it('tells the user when the server refuses the launch, and does not send anything to the TV', async () => {
    const { adapter, mocks } = fakeAdapter(CONNECTED)
    setCastSenderForTests(adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: ENABLED, [LAUNCH]: { ok: false } }))
    const { result } = renderHook(() => useScreenCast('ch-1', true))
    await waitFor(() => expect(result.current.available).toBe(true))

    await act(() => result.current.start('streamer'))

    expect(mocks.sendScreenCast).not.toHaveBeenCalled()
    expect(toast.error).toHaveBeenCalledTimes(1)
    expect(result.current.casting).toBe(false)
    expect(result.current.busy).toBe(false)
  })

  it('stop ends the session and the TV leaving ends the cast', async () => {
    const { adapter, mocks, emit } = fakeAdapter(CONNECTED)
    setCastSenderForTests(adapter)
    vi.stubGlobal('fetch', respond({ [CONFIG]: ENABLED, [LAUNCH]: { ok: true, body: { data: { launchToken: 'tok' } } } }))
    const { result } = renderHook(() => useScreenCast('ch-1', true))
    await waitFor(() => expect(result.current.available).toBe(true))
    await act(() => result.current.start('streamer'))
    expect(result.current.casting).toBe(true)

    act(() => result.current.stop())
    expect(mocks.endSession).toHaveBeenCalledWith(true)
    expect(result.current.casting).toBe(false)

    await act(() => result.current.start('streamer'))
    expect(result.current.casting).toBe(true)
    act(() => emit(DISCONNECTED))
    expect(result.current.casting).toBe(false)
    expect(useScreenCastStore.getState().casting).toBeNull()
  })
})
