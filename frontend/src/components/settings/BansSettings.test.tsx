import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { ServerBan } from '@/hooks/useMemberOverview'

const unban = vi.fn()
let bans: ServerBan[] = []
vi.mock('@/hooks/useMemberOverview', () => ({
  useBans: () => ({ data: bans, isLoading: false, isError: false }),
  useUnban: () => ({ mutateAsync: unban, isPending: false }),
}))

import { BansSettings } from './BansSettings'

const ban = (extra: Partial<ServerBan>): ServerBan => ({
  userId: 'u1',
  displayName: 'Bruno',
  username: 'bruno',
  avatarUrl: null,
  reason: null,
  bannedAt: '2026-11-10T12:00:00Z',
  bannedBy: { id: 'o', displayName: 'Ana' },
  ...extra,
})

describe('BansSettings', () => {
  beforeEach(() => {
    unban.mockReset().mockResolvedValue(undefined)
    bans = [ban({ reason: 'spam no geral' }), ban({ userId: 'u2', displayName: 'Carla', username: 'carla', bannedBy: null })]
  })

  it('lists who, by whom and why', () => {
    render(<BansSettings serverId="s1" />)
    const rows = screen.getAllByTestId('ban-row')
    expect(rows).toHaveLength(2)
    expect(within(rows[0]).getByText(/Banido por Ana/)).toBeInTheDocument()
    expect(within(rows[0]).getByText(/spam no geral/)).toBeInTheDocument()
    expect(within(rows[1]).getByText(/^Banido em/)).toBeInTheDocument()
  })

  it('searches by name or reason', async () => {
    render(<BansSettings serverId="s1" />)
    await userEvent.type(screen.getByRole('textbox', { name: 'Buscar banidos' }), 'spam')
    expect(screen.getAllByTestId('ban-row')).toHaveLength(1)
    await userEvent.clear(screen.getByRole('textbox', { name: 'Buscar banidos' }))
    await userEvent.type(screen.getByRole('textbox', { name: 'Buscar banidos' }), 'ninguém')
    expect(screen.getByText('Nenhum banido corresponde à busca')).toBeInTheDocument()
  })

  it('unbans after asking', async () => {
    render(<BansSettings serverId="s1" />)
    await userEvent.click(screen.getByRole('button', { name: 'Desbanir Carla' }))
    expect(unban).not.toHaveBeenCalled()
    await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Desbanir' }))
    expect(unban).toHaveBeenCalledWith({ serverId: 's1', userId: 'u2' })
  })

  it('says when nobody is banned', () => {
    bans = []
    render(<BansSettings serverId="s1" />)
    expect(screen.getByText('Ninguém foi banido')).toBeInTheDocument()
  })
})
