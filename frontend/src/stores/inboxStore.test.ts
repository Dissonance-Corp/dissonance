import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { useInboxStore } from './inboxStore'
import type { InboxItem } from '@/lib/inbox'

function nudge(id: string, read = false): InboxItem {
  return { id, kind: 'nudge', read, createdAt: '2026-11-19T10:00:00Z', data: { fromId: 'u', fromName: 'Ana', fromAvatar: null } }
}

function mention(id: string, read = false): InboxItem {
  return {
    id,
    kind: 'mention',
    read,
    createdAt: '2026-11-19T10:00:00Z',
    data: { serverId: 's', channelId: 'c', messageId: 'm', authorName: 'Ana', preview: 'oi' },
  }
}

function mockFetch(body: unknown = {}) {
  const fn = vi.fn(async (_url: string, _init?: RequestInit) => ({ ok: true, status: 200, json: async () => body }))
  vi.stubGlobal('fetch', fn)
  return fn
}

beforeEach(() => {
  useInboxStore.setState({ tab: 'all', items: [], unread: 0, loaded: false, loading: false, failed: false, hasMore: false })
})
afterEach(() => vi.unstubAllGlobals())

describe('inboxStore', () => {
  it('loads a page with its unread count, and the tab asks only for its kinds', async () => {
    const fetch = mockFetch({ items: [nudge('a'), nudge('b', true)], unread: 7 })
    await useInboxStore.getState().load()
    expect(useInboxStore.getState()).toMatchObject({ loaded: true, unread: 7, hasMore: false })
    expect(useInboxStore.getState().items.map((i) => i.id)).toEqual(['a', 'b'])

    await useInboxStore.getState().load('mentions')
    expect(fetch.mock.calls[1][0]).toContain('kinds=mention%2Creply')
    expect(useInboxStore.getState().tab).toBe('mentions')
  })

  it('a new item goes on top and counts; in another tab it only counts', () => {
    useInboxStore.getState().add(nudge('a'))
    useInboxStore.getState().add(nudge('a'))
    expect(useInboxStore.getState()).toMatchObject({ unread: 1 })

    useInboxStore.setState({ tab: 'mentions', items: [] })
    useInboxStore.getState().add(nudge('b'))
    useInboxStore.getState().add(mention('c'))
    useInboxStore.getState().add(mention('d', true))
    const s = useInboxStore.getState()
    expect(s.items.map((i) => i.id)).toEqual(['d', 'c'])
    expect(s.unread).toBe(3)
  })

  it("marking read here isn't counted twice when the server echoes it", async () => {
    const fetch = mockFetch()
    useInboxStore.setState({ items: [nudge('a'), nudge('b')], unread: 5 })

    await useInboxStore.getState().markRead(['a'])
    expect(fetch).toHaveBeenCalledWith('/api/inbox/read', expect.objectContaining({ body: JSON.stringify({ ids: ['a'] }) }))
    expect(useInboxStore.getState().unread).toBe(4)

    // The echo, plus one read on another device that isn't loaded here.
    useInboxStore.getState().applyRead({ ids: ['a', 'elsewhere'] })
    expect(useInboxStore.getState().unread).toBe(3)
    expect(useInboxStore.getState().items.find((i) => i.id === 'a')?.read).toBe(true)

    useInboxStore.getState().applyRead({ all: true })
    expect(useInboxStore.getState().unread).toBe(0)
    expect(useInboxStore.getState().items.every((i) => i.read)).toBe(true)
  })

  it('removing takes the item and, if unread, its count', async () => {
    mockFetch()
    useInboxStore.setState({ items: [nudge('a'), nudge('b', true)], unread: 2 })
    await useInboxStore.getState().remove('a')
    useInboxStore.getState().applyRemoved(['a', 'b'])
    expect(useInboxStore.getState()).toMatchObject({ items: [], unread: 1 })
  })
})
