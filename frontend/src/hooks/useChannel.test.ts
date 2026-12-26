import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useMessagingStore, type Message } from '@/stores/messagingStore'
import { fakeSocket, resetFakeSocket } from '@/test/fakeSocket'
import { useComposerStore } from '@/stores/composerStore'

const me = { id: 'u1', displayName: 'Ana', avatarUrl: null }
let currentUser: typeof me | null = me

vi.mock('@/lib/socket', () => ({ getSocket: () => fakeSocket }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser }) }))
// Thread events refresh queries; nothing to refresh here.
const fakeQueryClient = vi.hoisted(() => ({ invalidateQueries: () => {}, setQueryData: () => {} }))
vi.mock('@tanstack/react-query', async (orig) => ({
  ...(await orig<typeof import('@tanstack/react-query')>()),
  useQueryClient: () => fakeQueryClient,
}))

import { useChannel } from './useChannel'

const msg = (id: string, extra: Partial<Message> = {}): Message => ({
  id,
  content: `msg ${id}`,
  channelId: 'c1',
  authorId: 'u2',
  authorName: 'Bia',
  authorAvatar: null,
  replyToId: null,
  editedAt: null,
  deleted: false,
  reactions: [],
  attachments: [],
  insertedAt: '2026-11-09T10:00:00Z',
  ...extra,
})

const messages = () => useMessagingStore.getState().messages.c1 ?? []

beforeEach(() => {
  resetFakeSocket()
  currentUser = me
  useMessagingStore.setState({ messages: {}, unread: { c1: 3 }, typing: {}, hasMore: {}, lastReadMessageId: {} })
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => ({ ok: true, json: async () => ({ messages: [msg('m1'), msg('m2')], has_more: true }) }))
  )
})

afterEach(() => vi.unstubAllGlobals())

async function joined() {
  const hook = renderHook(() => useChannel('c1'))
  const ch = fakeSocket.channels['channel:c1']
  act(() => ch.joinPush.reply('ok', { last_read_message_id: 'm1' }))
  await waitFor(() => expect(messages()).toHaveLength(2))
  return { hook, ch }
}

describe('useChannel', () => {
  it('joins channel:<id>, then loads the history and clears the unread count', async () => {
    const { ch } = await joined()

    expect(ch.joined).toBe(true)
    expect(fetch).toHaveBeenCalledWith('/api/channels/c1/messages?limit=50', expect.objectContaining({ credentials: 'include' }))
    expect(useMessagingStore.getState().hasMore.c1).toBe(true)
    expect(useMessagingStore.getState().lastReadMessageId.c1).toBe('m1')
    expect(useMessagingStore.getState().unread.c1 ?? 0).toBe(0)
  })

  it('does nothing without a signed-in user or a channel', () => {
    currentUser = null
    renderHook(() => useChannel('c1'))
    currentUser = me
    renderHook(() => useChannel(undefined))
    expect(Object.keys(fakeSocket.channels)).toHaveLength(0)
  })

  it('applies what the others do in real time', async () => {
    const { ch } = await joined()

    act(() => ch.emit('new_message', msg('m3')))
    expect(messages().map((m) => m.id)).toEqual(['m1', 'm2', 'm3'])

    act(() => ch.emit('message_edited', { id: 'm1', content: 'editada', editedAt: '2026-11-09T11:00:00Z' }))
    expect(messages()[0]).toMatchObject({ content: 'editada', editedAt: '2026-11-09T11:00:00Z' })

    act(() => ch.emit('message_deleted', { id: 'm2' }))
    expect(messages()[1]).toMatchObject({ deleted: true, content: '[deleted]' })

    act(() => ch.emit('message_pinned', { id: 'm3', pinned: true }))
    expect(messages()[2].pinned).toBe(true)

    act(() => ch.emit('reaction_added', { messageId: 'm3', emoji: '👍', userId: 'u2', count: 1 }))
    act(() => ch.emit('reaction_added', { messageId: 'm3', emoji: '👍', userId: 'u3', count: 2 }))
    expect(messages()[2].reactions).toEqual([{ emoji: '👍', count: 2, userIds: ['u2', 'u3'] }])

    act(() => ch.emit('reaction_removed', { messageId: 'm3', emoji: '👍', userId: 'u2', count: 1 }))
    expect(messages()[2].reactions).toEqual([{ emoji: '👍', count: 1, userIds: ['u3'] }])
    act(() => ch.emit('reaction_removed', { messageId: 'm3', emoji: '👍', userId: 'u3', count: 0 }))
    expect(messages()[2].reactions).toEqual([])

    act(() => ch.emit('typing', { userId: 'u2', displayName: 'Bia', typing: true }))
    expect(useMessagingStore.getState().typing.c1).toEqual([expect.objectContaining({ userId: 'u2' })])
  })

  it('shows my message at once, then confirms it with the id the server gave', async () => {
    const { hook, ch } = await joined()

    await act(() => hook.result.current.sendMessage({ content: 'oi!', replyToId: 'm1' }))
    const sent = ch.pushes.find((p) => p.event === 'new_message')!
    expect(sent.payload).toMatchObject({ content: 'oi!', reply_to_id: 'm1' })
    expect(messages().at(-1)).toMatchObject({ content: 'oi!', pending: true, authorId: 'u1' })

    act(() => sent.reply('ok', { id: 'm9' }))
    expect(messages().at(-1)).toMatchObject({ id: 'm9', pending: false })
    expect(ch.pushes.find((p) => p.event === 'mark_read')?.payload).toEqual({ message_id: 'm9' })
  })

  it('marks my message as failed when the server refuses it', async () => {
    const { hook, ch } = await joined()

    await act(() => hook.result.current.sendMessage({ content: 'não vai' }))
    act(() => ch.pushes.find((p) => p.event === 'new_message')!.reply('error', { reason: 'insufficient_permissions' }))
    expect(messages().at(-1)).toMatchObject({ content: 'não vai', failed: true })

    // Deleting it only takes it off the list: the server never had it.
    act(() => hook.result.current.deleteMessage(messages().at(-1)!.id))
    expect(messages().some((m) => m.content === 'não vai')).toBe(false)
    expect(ch.pushes.some((p) => p.event === 'delete_message')).toBe(false)
  })

  it('a message refused by slow mode goes back to the composer', async () => {
    const { hook, ch } = await joined()

    await act(() => hook.result.current.sendMessage({ content: 'calma' }))
    act(() => ch.pushes.find((p) => p.event === 'new_message')!.reply('error', { reason: 'slowmode', retry_after: 20 }))
    expect(messages().some((m) => m.content === 'calma')).toBe(false)
    expect(useComposerStore.getState().take('c1')).toBe('calma')
  })

  it('link previews arriving later land on the message; the author can remove them', async () => {
    const { hook, ch } = await joined()
    const card = { url: 'https://x.com', title: 'X' }
    act(() => ch.emit('message_embeds', { id: 'm2', embeds: [card] }))
    expect(messages().find((m) => m.id === 'm2')?.embeds).toEqual([card])

    act(() => hook.result.current.suppressEmbeds('m2'))
    expect(ch.pushes.some((p) => p.event === 'suppress_embeds' && (p.payload as { message_id: string }).message_id === 'm2')).toBe(true)
  })

  it('sends reactions, pins and typing over the channel', async () => {
    const { hook, ch } = await joined()

    act(() => {
      hook.result.current.addReaction('m1', '🔥')
      hook.result.current.removeReaction('m1', '🔥')
      hook.result.current.pinMessage('m1')
      hook.result.current.unpinMessage('m1')
      hook.result.current.sendTyping()
    })

    expect(ch.pushes.map((p) => p.event)).toEqual(
      expect.arrayContaining(['add_reaction', 'remove_reaction', 'pin_message', 'unpin_message', 'typing_start'])
    )
  })

  it('loads older messages before the oldest one', async () => {
    const { hook } = await joined()
    act(() => hook.result.current.loadMore())
    await waitFor(() => expect(fetch).toHaveBeenLastCalledWith('/api/channels/c1/messages?limit=50&before=m1', expect.anything()))
  })

  it('leaves the channel and clears who is typing when the screen closes', async () => {
    const { hook, ch } = await joined()
    act(() => ch.emit('typing', { userId: 'u2', displayName: 'Bia', typing: true }))

    hook.unmount()
    expect(ch.left).toBe(true)
    expect(useMessagingStore.getState().typing.c1 ?? []).toEqual([])
  })
})
