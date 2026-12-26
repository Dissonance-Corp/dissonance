import { act, renderHook } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import type { ReactNode } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import { useMessagingStore } from '@/stores/messagingStore'
import { useToastStore } from '@/stores/toastStore'
import { useFocusStore } from '@/stores/focusStore'
import { fakeSocket, resetFakeSocket } from '@/test/fakeSocket'
import type { E2ee } from '@/e2ee/client'
import type { Conversation } from '@/hooks/useConversations'
import { startE2ee, stopE2ee } from '@/e2ee/session'

let me = { id: 'u1', displayName: 'Ana', status: 'online' }
const navigate = vi.fn()
const sounds = vi.hoisted(() => ({ play: vi.fn() }))
/** How many times an event's sound played. */
const played = (event: string) => sounds.play.mock.calls.filter(([e]) => e === event).length

vi.mock('@/lib/socket', () => ({ getSocket: () => fakeSocket }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: me }) }))
vi.mock('@/lib/soundEffects', () => ({ playSound: sounds.play }))
vi.mock('@/lib/reminders', () => ({ fetchPendingReminders: async () => [], deleteReminder: async () => {} }))
vi.mock('react-router-dom', async (orig) => ({ ...(await orig<typeof import('react-router-dom')>()), useNavigate: () => navigate }))

import { useUserNotifications } from './useUserNotifications'

let queryClient: QueryClient

function start() {
  queryClient = new QueryClient()
  vi.spyOn(queryClient, 'invalidateQueries')
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>
      <MemoryRouter>{children}</MemoryRouter>
    </QueryClientProvider>
  )
  const hook = renderHook(() => useUserNotifications(), { wrapper })
  const ch = fakeSocket.channels['user:u1']
  return { hook, ch }
}

const invalidated = () =>
  (queryClient.invalidateQueries as unknown as ReturnType<typeof vi.fn>).mock.calls.map(([arg]) => arg?.queryKey)
const toasts = () => useToastStore.getState().toasts.map((t) => t.title)

beforeEach(async () => {
  resetFakeSocket()
  me = { id: 'u1', displayName: 'Ana', status: 'online' }
  navigate.mockReset()
  sounds.play.mockReset()
  useMessagingStore.setState({ unread: {}, channelToServer: {} })
  useToastStore.setState({ toasts: [] })
  useFocusStore.setState({ muted: {} })
  vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, json: async () => ({ data: [] }) })))
  await i18n.changeLanguage('en')
})

afterEach(() => vi.unstubAllGlobals())

describe('useUserNotifications', () => {
  it('joins user:<id> and refreshes the servers on every (re)join', () => {
    const { ch } = start()
    expect(ch.joined).toBe(true)
    act(() => ch.joinPush.reply('ok'))
    expect(invalidated()).toContainEqual(['channels'])
  })

  it('a DM elsewhere counts as unread and plays the sound; not on "do not disturb"', () => {
    const { ch, hook } = start()
    act(() => ch.emit('new_dm', { conversationId: 'd1', message: { authorName: 'Bia', content: 'oi' } }))
    expect(useMessagingStore.getState().unread.d1).toBe(1)
    expect(played('dm')).toBe(1)
    expect(invalidated()).toContainEqual(['conversations'])

    hook.unmount()
    me = { ...me, status: 'dnd' }
    const again = start()
    act(() => again.ch.emit('new_dm', { conversationId: 'd1', message: {} }))
    expect(played('dm')).toBe(1)
  })

  it('a server message counts as unread, unless the channel is silenced', () => {
    const { ch } = start()
    act(() => ch.emit('new_server_message', { serverId: 's1', channelId: 'c1', message: { content: 'oi' } }))
    expect(useMessagingStore.getState().unread.c1).toBe(1)

    useFocusStore.setState({ muted: { c2: '2026-11-09T10:00:00Z' } })
    act(() => ch.emit('new_server_message', { serverId: 's1', channelId: 'c2', message: {} }))
    expect(useMessagingStore.getState().unread.c2).toBeUndefined()
  })

  it('removed from a server: tells why (kicked), says nothing when I left', () => {
    const { ch } = start()
    act(() => ch.emit('server_removed', { serverId: 's1', serverName: 'Casa', reason: 'kicked' }))
    expect(toasts()).toContain('You were kicked from Casa.')
    expect(invalidated()).toContainEqual(['servers'])

    act(() => ch.emit('server_removed', { serverId: 's2', serverName: 'Outra', reason: 'left' }))
    expect(toasts()).toHaveLength(1)
  })

  it('friendship events refresh the friends and the DMs', () => {
    const { ch } = start()
    act(() => ch.emit('friend_removed', {}))
    expect(invalidated()).toEqual(expect.arrayContaining([['friends'], ['friend-requests'], ['conversations']]))
  })

  it('a nudge plays its own sound and shows who sent it', () => {
    const { ch } = start()
    act(() => ch.emit('nudge_received', { fromName: 'Bia' }))
    expect(played('nudge')).toBeGreaterThan(0)
    expect(toasts().join(' ')).toContain('Bia')
  })

  it('leaves the channel on sign-out (unmount)', () => {
    const { hook, ch } = start()
    hook.unmount()
    expect(ch.left).toBe(true)
  })
  it('an encrypted DM: this browser reads it, and the list never shows the line kept for old apps', async () => {
    const sync = vi.fn(async (_conversation: string) => [])
    startE2ee('u1', () => ({ open: async () => ({ deviceId: 'd' }), onUpdates: () => () => {}, sync, message: async () => undefined, close() {} }) as unknown as E2ee)
    try {
      const { ch } = start()
      queryClient.setQueryData(['conversations'], [{ id: 'd1', lastMessage: null }, { id: 'd2', lastMessage: null }])
      const message = { id: 'm1', authorName: 'Bia', content: 'Mensagem criptografada. Atualize o Dissonance para ler.', encrypted: true }
      await act(async () => ch.emit('new_dm', { conversationId: 'd1', message }))
      expect(sync).toHaveBeenCalledWith('d1')
      const [first] = queryClient.getQueryData<Conversation[]>(['conversations']) ?? []
      // The list asks the engine for the text of a message marked like this.
      expect(first).toMatchObject({ id: 'd1', lastMessage: { id: 'm1', encrypted: true } })
      expect(useMessagingStore.getState().unread.d1).toBe(1)

      // A welcome for this browser's device: it joins that conversation's group.
      await act(async () => ch.emit('e2ee_welcome', { conversationId: 'd2', device: 'd' }))
      expect(sync).toHaveBeenCalledWith('d2')
    } finally {
      stopE2ee()
    }
  })

  it('a channel message sounds as a mention, a reply or a plain message', () => {
    const { ch } = start()
    act(() => ch.emit('new_server_message', { serverId: 's1', channelId: 'c1', message: {}, mentioned: true, repliedTo: true }))
    act(() => ch.emit('new_server_message', { serverId: 's1', channelId: 'c1', message: {}, repliedTo: true }))
    act(() => ch.emit('new_server_message', { serverId: 's1', channelId: 'c1', message: {} }))
    expect(sounds.play.mock.calls.map(([e]) => e)).toEqual(['mention', 'reply', 'message'])
  })
})
