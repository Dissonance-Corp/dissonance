import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import type { AutoModSettings as Settings, ModFlag } from '@/hooks/useAutoMod'
import type { ServerDetail } from '@/hooks/useServers'

const update = vi.fn()
const resolve = vi.fn()
let settings: Settings
let flags: ModFlag[] = []
vi.mock('@/hooks/useAutoMod', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/hooks/useAutoMod')>()),
  useAutoModSettings: () => ({ data: settings, isLoading: false }),
  useUpdateAutoMod: () => ({ mutateAsync: update, isPending: false }),
  useModFlags: () => ({ data: flags, isLoading: false, isError: false }),
  useResolveFlag: () => ({ mutateAsync: resolve, isPending: false }),
}))

import { AutoModSettings } from './AutoModSettings'

const server = {
  id: 's1',
  name: 'Gaming Night',
  ownerId: 'ana',
  members: [{ userId: 'bruno', displayName: 'Bruno', avatarUrl: null, role: null }],
} as unknown as ServerDetail

const flag = (extra: Partial<ModFlag>): ModFlag => ({
  id: 'f1',
  channelId: 'c1',
  channelName: 'geral',
  messageId: 'm1',
  author: { id: 'bruno', displayName: 'Bruno', avatarUrl: null },
  content: 'vou te achar na saída',
  context: [{ author: 'Carla', content: 'você roubou meu kill' }],
  categories: ['threat'],
  severity: 'high',
  reason: 'Ameaça a outra pessoa.',
  source: 'ai',
  status: 'open',
  action: null,
  reviewedBy: null,
  reviewedAt: null,
  createdAt: new Date().toISOString(),
  ...extra,
})

const all = { canManage: true, canReview: true, canDelete: true, canModerateMembers: true }

function show(access = all) {
  return render(
    <MemoryRouter>
      <AutoModSettings server={server} access={access} onJump={() => {}} />
    </MemoryRouter>
  )
}

describe('AutoModSettings', () => {
  beforeEach(() => {
    update.mockReset().mockResolvedValue(undefined)
    resolve.mockReset().mockResolvedValue(undefined)
    settings = { enabled: false, words: ['noob lixo'], aiAvailable: true, open: 1 }
    flags = [flag({})]
  })

  it('the owner turns it on and edits the banned words', async () => {
    show()
    await userEvent.click(screen.getByTestId('automod-toggle'))
    expect(update).toHaveBeenCalledWith({ serverId: 's1', enabled: true })
    await userEvent.type(screen.getByLabelText('Palavras proibidas'), 'vende conta{Enter}')
    expect(update).toHaveBeenCalledWith({ serverId: 's1', words: ['noob lixo', 'vende conta'] })
    await userEvent.click(screen.getByRole('button', { name: 'Remover noob lixo' }))
    expect(update).toHaveBeenCalledWith({ serverId: 's1', words: [] })
  })

  it('shows who, how serious, why and the conversation, and records a decision', async () => {
    show()
    const card = screen.getByTestId('automod-flag')
    expect(within(card).getByText('Alta')).toBeInTheDocument()
    expect(within(card).getByText('Ameaça')).toBeInTheDocument()
    expect(within(card).getByText('Ameaça a outra pessoa.')).toBeInTheDocument()
    expect(within(card).queryByText('você roubou meu kill')).not.toBeInTheDocument()
    await userEvent.click(within(card).getByRole('button', { name: 'Ver a conversa' }))
    expect(within(card).getByText('você roubou meu kill')).toBeInTheDocument()

    await userEvent.click(within(card).getByTestId('automod-dismiss'))
    expect(resolve).toHaveBeenCalledWith({ serverId: 's1', flagId: 'f1', action: 'dismiss' })
  })

  it('offers only what the moderator may do', () => {
    show({ canManage: false, canReview: true, canDelete: false, canModerateMembers: false })
    expect(screen.queryByTestId('automod-toggle')).not.toBeInTheDocument()
    expect(screen.queryByTestId('automod-delete')).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Banir' })).not.toBeInTheDocument()
    expect(screen.getByTestId('automod-dismiss')).toBeInTheDocument()
  })

  it('says when there is nothing to review', () => {
    flags = []
    show()
    expect(screen.getByTestId('automod-empty')).toHaveTextContent('Nada para revisar')
  })
})
