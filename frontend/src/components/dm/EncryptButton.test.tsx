import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import i18n from '@/i18n'
import type { Conversation } from '@/hooks/useConversations'
import type { E2ee } from '@/e2ee/client'
import { startE2ee, stopE2ee } from '@/e2ee/session'
import { useToastStore } from '@/stores/toastStore'
import { EncryptButton } from './EncryptButton'

vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'ana' } }) }))

const person = (id: string, displayName: string) => ({ id, displayName, avatarUrl: null, status: null })

const conversation = (extra: Partial<Conversation> = {}): Conversation => ({
  id: 'conv',
  insertedAt: '2026-11-15T10:00:00Z',
  kind: 'direct',
  name: null,
  iconUrl: null,
  ownerId: null,
  members: [person('ana', 'Ana'), person('bruno', 'Bruno')],
  recipient: person('bruno', 'Bruno'),
  lastMessage: null,
  ...extra,
})

const enable = vi.fn(async (_conversation: string) => [])
let queryClient: QueryClient

async function show(c: Conversation, { ready = true } = {}) {
  const open = ready ? async () => ({ deviceId: 'd1' }) : () => Promise.reject(new Error('no'))
  const numbers = {
    check: async () => [],
    safetyNumber: async () => ({ digits: '1'.repeat(60), scannable: new Uint8Array(62) }),
    trust: async () => 'unverified',
    hasAccountKey: async () => false,
  }
  startE2ee('ana', () => ({ open, onUpdates: () => () => {}, enable, close() {}, ...numbers }) as unknown as E2ee)
  await new Promise((resolve) => setTimeout(resolve, 0))
  queryClient = new QueryClient()
  vi.spyOn(queryClient, 'invalidateQueries')
  render(
    <QueryClientProvider client={queryClient}>
      <EncryptButton conversation={c} />
    </QueryClientProvider>
  )
}

const toasts = () => useToastStore.getState().toasts.map((t) => t.title)

beforeEach(async () => {
  enable.mockReset().mockResolvedValue([])
  useToastStore.setState({ toasts: [] })
  await i18n.changeLanguage('en')
})

afterEach(() => {
  stopE2ee()
})

describe('the lock in a conversation header', () => {
  it('is closed in an encrypted conversation, whatever the settings say', async () => {
    await show(conversation({ e2ee: { protocol: 'mls1', generation: 0, group: 'conv:0', since: null } }), { ready: false })
    expect(screen.getByTestId('e2ee-on')).toHaveAccessibleName('End-to-end encrypted')
    expect(screen.queryByTestId('e2ee-turn-on')).toBeNull()
  })

  it('offers to turn it on wherever encryption runs, with nothing to switch on first', async () => {
    await show(conversation())
    expect(screen.getByTestId('e2ee-turn-on')).toBeInTheDocument()
    expect(screen.queryByTestId('e2ee-on')).toBeNull()
  })

  it('offers nothing when encryption cannot run in this browser', async () => {
    await show(conversation(), { ready: false })
    expect(screen.queryByTestId('e2ee-turn-on')).toBeNull()
  })

  it('asks before turning encryption on, and can be called off', async () => {
    await show(conversation())
    await userEvent.click(screen.getByRole('button', { name: 'Encrypt this conversation' }))
    expect(screen.getByTestId('e2ee-confirm')).toHaveTextContent("This can't be undone.")
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(screen.queryByTestId('e2ee-confirm')).toBeNull()
    expect(enable).not.toHaveBeenCalled()
  })

  it('opens the safety numbers from the closed lock', async () => {
    await show(conversation({ e2ee: { protocol: 'mls1', generation: 0, group: 'conv:0', since: null } }))
    await userEvent.click(screen.getByTestId('e2ee-on'))
    expect(await screen.findByTestId('safety-numbers')).toBeInTheDocument()
    expect(screen.getByText('Safety numbers')).toBeInTheDocument()
    expect(await screen.findByTestId('safety-digits')).toHaveAttribute('data-digits', '1'.repeat(60))
  })

  it('turns it on, says so, and reads the conversation again', async () => {
    await show(conversation())
    await userEvent.click(screen.getByTestId('e2ee-turn-on'))
    await userEvent.click(screen.getByRole('button', { name: 'Encrypt' }))
    await waitFor(() => expect(toasts()).toContain('This conversation is now end-to-end encrypted.'))
    expect(enable).toHaveBeenCalledWith('conv')
    expect(queryClient.invalidateQueries).toHaveBeenCalledWith({ queryKey: ['conversations'] })
    expect(screen.queryByTestId('e2ee-confirm')).toBeNull()
  })

  it('says who is missing when someone has no app that can read encrypted messages', async () => {
    enable.mockRejectedValue(Object.assign(new Error('x'), { code: 'MembersWithoutDevices', users: ['bruno'] }))
    await show(conversation())
    await userEvent.click(screen.getByTestId('e2ee-turn-on'))
    await userEvent.click(screen.getByRole('button', { name: 'Encrypt' }))
    await waitFor(() => expect(toasts().join(' ')).toContain('Bruno must open a version of Dissonance that supports it first'))
    // The question stays, to try again.
    expect(screen.getByTestId('e2ee-confirm')).toBeInTheDocument()
  })
})

describe('a conversation with someone of another instance (docs/federation.md 9.1)', () => {
  it('is turned on by itself by the app of one of its hub’s people, with nothing to press', async () => {
    await show(conversation({ e2eeRequired: true, hub: null }))
    await waitFor(() => expect(enable).toHaveBeenCalledWith('conv'))
    await waitFor(() => expect(queryClient.invalidateQueries).toHaveBeenCalled())
    expect(screen.queryByTestId('e2ee-turn-on')).toBeNull()
  })

  it('is waited for on the other instance', async () => {
    await show(conversation({ e2eeRequired: true, hub: 'a.example' }))
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(enable).not.toHaveBeenCalled()
    expect(screen.queryByTestId('e2ee-turn-on')).toBeNull()
  })
})
