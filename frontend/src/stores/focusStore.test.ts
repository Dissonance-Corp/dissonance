import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook } from '@testing-library/react'
import { defaultServerNotifications } from '@/lib/focus'
import { useChannelLevel, useFocusStore, isChannelMuted, isServerMuted } from './focusStore'
import { useMessagingStore } from './messagingStore'

function mockFetch(handler: (url: string, init?: RequestInit) => { ok: boolean; body?: unknown }) {
  const fn = vi.fn(async (url: string, init?: RequestInit) => {
    const r = handler(url, init)
    return { ok: r.ok, status: r.ok ? 200 : 404, json: async () => r.body }
  })
  vi.stubGlobal('fetch', fn)
  return fn
}

beforeEach(() => {
  useFocusStore.getState().reset()
  useMessagingStore.setState({ unread: {}, channelToServer: {} })
})
afterEach(() => vi.unstubAllGlobals())

describe('focusStore', () => {
  it('load replaces the local list with the server one', async () => {
    mockFetch(() => ({ ok: true, body: { muted: [{ channelId: 'c1', mutedAt: '2024-05-01T10:00:00Z' }] } }))
    await useFocusStore.getState().load()

    const s = useFocusStore.getState()
    expect(s.loaded).toBe(true)
    expect(s.muted).toEqual({ c1: '2024-05-01T10:00:00Z' })
    expect(isChannelMuted('c1')).toBe(true)
    expect(isChannelMuted('c2')).toBe(false)
    expect(isChannelMuted(undefined)).toBe(false)
  })

  it('mute stores the channel and clears its unread badge', async () => {
    useMessagingStore.getState().incrementUnread('c1', 'srv')
    mockFetch(() => ({ ok: true, body: { channelId: 'c1', mutedAt: '2024-05-01T10:00:00Z' } }))

    expect(await useFocusStore.getState().mute('c1')).toBe(true)

    expect(isChannelMuted('c1')).toBe(true)
    expect(useMessagingStore.getState().unread['c1']).toBe(0)
  })

  it('mute does nothing locally when the server refuses', async () => {
    mockFetch(() => ({ ok: false }))
    expect(await useFocusStore.getState().mute('c1')).toBe(false)
    expect(isChannelMuted('c1')).toBe(false)
  })

  it('unmute removes only that channel', async () => {
    useFocusStore.setState({ muted: { c1: 'x', c2: 'y' } })
    mockFetch(() => ({ ok: true }))

    expect(await useFocusStore.getState().unmute('c1')).toBe(true)
    expect(useFocusStore.getState().muted).toEqual({ c2: 'y' })
  })

  it('unmute keeps the channel muted when the server refuses', async () => {
    useFocusStore.setState({ muted: { c1: 'x' } })
    mockFetch(() => ({ ok: false }))

    expect(await useFocusStore.getState().unmute('c1')).toBe(false)
    expect(isChannelMuted('c1')).toBe(true)
  })

  it('muteFor asks the server for the minutes and keeps the end it returns', async () => {
    const end = new Date(Date.now() + 3_600_000).toISOString()
    const fetch = mockFetch(() => ({ ok: true, body: { channelId: 'c1', mutedAt: '2024-05-01T10:00:00Z', mutedUntil: end } }))

    expect(await useFocusStore.getState().muteFor('c1', 3_600_000)).toBe(true)

    expect(JSON.parse(fetch.mock.calls[0][1]!.body as string)).toEqual({ minutes: 60 })
    expect(isChannelMuted('c1')).toBe(true)
    expect(useFocusStore.getState().mutedUntil.c1).toBe(Date.parse(end))
  })

  it('"Sempre" has no end, and turning it back on forgets the end', async () => {
    useFocusStore.setState({ mutedUntil: { c1: Date.now() + 60_000 } })
    mockFetch(() => ({ ok: true, body: { channelId: 'c1', mutedAt: '2024-05-01T10:00:00Z' } }))

    await useFocusStore.getState().muteFor('c1', null)
    expect(useFocusStore.getState().mutedUntil.c1).toBeUndefined()

    useFocusStore.setState({ mutedUntil: { c1: Date.now() + 60_000 } })
    await useFocusStore.getState().unmute('c1')
    expect(useFocusStore.getState().mutedUntil.c1).toBeUndefined()
  })

  it('load reads the end of timed silences and the notification levels', async () => {
    const end = '2030-01-01T00:00:00Z'
    mockFetch(() => ({
      ok: true,
      body: {
        muted: [{ channelId: 'c1', mutedAt: '2024-05-01T10:00:00Z', mutedUntil: end }],
        levels: [{ channelId: 'c2', level: 'mentions' }],
      },
    }))

    await useFocusStore.getState().load()

    expect(useFocusStore.getState().mutedUntil).toEqual({ c1: Date.parse(end) })
    expect(useFocusStore.getState().levels).toEqual({ c2: 'mentions' })
  })

  it('silencing a server clears its counts, and other devices follow', async () => {
    const m = useMessagingStore.getState()
    m.incrementUnread('c1', 'srv')
    m.incrementUnread('c2', 'other')
    const settings = { ...defaultServerNotifications('srv'), muted: true }
    const fetch = mockFetch(() => ({ ok: true, body: settings }))

    expect(await useFocusStore.getState().muteServerFor('srv', 900_000)).toBe(true)
    expect(fetch.mock.calls[0][0]).toBe('/api/servers/srv/mute')
    expect(JSON.parse(fetch.mock.calls[0][1]!.body as string)).toEqual({ minutes: 15 })
    expect(isServerMuted('srv')).toBe(true)
    expect(useMessagingStore.getState().unread).toEqual({ c1: 0, c2: 1 })

    useFocusStore.getState().applyServer({ ...settings, muted: false })
    expect(isServerMuted('srv')).toBe(false)
  })

  it("a server's level is its channels', but those with their own", async () => {
    const m = useMessagingStore.getState()
    m.incrementUnread('c1', 'srv')
    m.incrementUnread('c2', 'srv')
    useFocusStore.setState({ levels: { c2: 'all' } })
    mockFetch(() => ({ ok: true, body: { ...defaultServerNotifications('srv'), level: 'mentions' } }))

    expect(await useFocusStore.getState().updateServer('srv', { level: 'mentions' })).toBe(true)
    expect(useMessagingStore.getState().unread).toEqual({ c1: 0, c2: 1 })
    expect(renderHook(() => useChannelLevel('c1')).result.current).toBe('mentions')
    expect(renderHook(() => useChannelLevel('c2')).result.current).toBe('all')

    // Over the server's, "all" is a choice of its own.
    await useFocusStore.getState().setLevel('c1', 'all')
    expect(useFocusStore.getState().levels.c1).toBe('all')
  })

  it('setLevel saves on the server; "all" forgets the choice', async () => {
    useMessagingStore.getState().incrementUnread('c1', 'srv')
    const fetch = mockFetch(() => ({ ok: true, body: { channelId: 'c1', level: 'none' } }))

    expect(await useFocusStore.getState().setLevel('c1', 'none')).toBe(true)
    expect(JSON.parse(fetch.mock.calls[0][1]!.body as string)).toEqual({ level: 'none' })
    expect(useFocusStore.getState().levels.c1).toBe('none')
    expect(useMessagingStore.getState().unread['c1']).toBe(0)

    await useFocusStore.getState().setLevel('c1', 'all')
    expect(useFocusStore.getState().levels.c1).toBeUndefined()
  })
})
