import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { useMessagingStore } from '@/stores/messagingStore'
import { useToastStore } from '@/stores/toastStore'
import { fakeSocket, resetFakeSocket } from '@/test/fakeSocket'

const me = { id: 'u1', displayName: 'Ana', avatarUrl: null }

vi.mock('@/lib/socket', () => ({ getSocket: () => fakeSocket }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: me }) }))

import { useDmChannel } from './useDmChannel'

// What the server sends (DmController / DmChannel `serialize_message`).
const wire = (id: string, extra: Record<string, unknown> = {}) => ({
  id,
  content: `dm ${id}`,
  conversationId: 'd1',
  authorId: 'u2',
  authorName: 'Bia',
  authorAvatar: null,
  attachments: [],
  replyToId: null,
  editedAt: null,
  deleted: false,
  pinned: false,
  insertedAt: '2026-11-09T10:00:00Z',
  ...extra,
})

const messages = () => useMessagingStore.getState().messages.d1 ?? []

beforeEach(() => {
  resetFakeSocket()
  useMessagingStore.setState({ messages: {}, unread: { d1: 2 }, typing: {}, hasMore: {} })
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => ({ ok: true, json: async () => ({ messages: [wire('a'), wire('b', { authorName: null })], has_more: false }) }))
  )
})

afterEach(() => vi.unstubAllGlobals())

async function joined() {
  const hook = renderHook(() => useDmChannel('d1'))
  const ch = fakeSocket.channels['dm:d1']
  act(() => ch.joinPush.reply('ok', {}))
  await waitFor(() => expect(messages()).toHaveLength(2))
  return { hook, ch }
}

describe('useDmChannel', () => {
  it('joins dm:<id> and loads the history in the app shape', async () => {
    await joined()
    expect(fetch).toHaveBeenCalledWith('/api/dm/d1/messages?limit=50', expect.anything())
    expect(messages()[0]).toMatchObject({ id: 'a', channelId: 'd1', reactions: [], pinned: false })
    // A message without the author's name still shows someone.
    expect(messages()[1].authorName).toBeTruthy()
    expect(useMessagingStore.getState().unread.d1 ?? 0).toBe(0)
  })

  it('a failed history load leaves the list empty', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: false, json: async () => ({}) })))
    renderHook(() => useDmChannel('d1'))
    act(() => fakeSocket.channels['dm:d1'].joinPush.reply('ok', {}))
    await waitFor(() => expect(fetch).toHaveBeenCalled())
    expect(messages()).toEqual([])
  })

  it('applies new, edited, deleted and pinned messages', async () => {
    const { ch } = await joined()

    act(() => ch.emit('new_message', wire('c')))
    act(() => ch.emit('message_edited', { id: 'a', content: 'editada', editedAt: '2026-11-09T11:00:00Z' }))
    act(() => ch.emit('message_deleted', { id: 'b' }))
    act(() => ch.emit('message_pinned', { id: 'c', pinned: true }))

    expect(messages().map((m) => [m.id, m.content, m.deleted, m.pinned])).toEqual([
      ['a', 'editada', false, false],
      ['b', '[deleted]', true, false],
      ['c', 'dm c', false, true],
    ])
  })

  it('sends with an optimistic message that the server confirms', async () => {
    const { hook, ch } = await joined()

    await act(() => hook.result.current.sendMessage({ content: 'oi' }))
    expect(messages().at(-1)).toMatchObject({ content: 'oi', pending: true })

    act(() => ch.pushes.find((p) => p.event === 'new_message')!.reply('ok', { id: 'z' }))
    expect(messages().at(-1)).toMatchObject({ id: 'z', pending: false })
  })

  it('a refusal (e.g. no longer friends) marks the message as failed', async () => {
    const { hook, ch } = await joined()

    await act(() => hook.result.current.sendMessage({ content: 'oi' }))
    act(() => ch.pushes.find((p) => p.event === 'new_message')!.reply('error', { reason: 'not_friends' }))
    expect(messages().at(-1)).toMatchObject({ content: 'oi', failed: true })
    expect(useToastStore.getState().toasts.at(-1)).toMatchObject({ type: 'error', title: 'Vocês precisam ser amigos para conversar' })
  })

  it('edits, deletes, pins and types over the channel', async () => {
    const { hook, ch } = await joined()

    act(() => {
      hook.result.current.editMessage('a', 'nova')
      hook.result.current.deleteMessage('b')
      hook.result.current.pinMessage('a')
      hook.result.current.unpinMessage('a')
      hook.result.current.sendTyping()
    })

    expect(ch.pushes.map((p) => [p.event, p.payload])).toEqual(
      expect.arrayContaining([
        ['edit_message', { message_id: 'a', content: 'nova' }],
        ['delete_message', { message_id: 'b' }],
        ['pin_message', { message_id: 'a' }],
        ['unpin_message', { message_id: 'a' }],
        ['typing_start', {}],
      ])
    )
  })

  it('leaves the channel when the conversation closes', async () => {
    const { hook, ch } = await joined()
    hook.unmount()
    expect(ch.left).toBe(true)
  })
})
