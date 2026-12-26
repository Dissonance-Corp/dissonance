import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, within } from '@testing-library/react'
import i18n from '@/i18n'
import { AdminSecurity } from './AdminSecurity'
import type { SecurityMinute, SecurityOverview } from '@/hooks/useAdmin'
import { toast } from '@/stores/toastStore'

const state = vi.hoisted(() => ({
  data: undefined as SecurityOverview | undefined,
  block: vi.fn(),
  unblock: vi.fn(),
}))

vi.mock('@/hooks/useAdmin', () => ({
  BLOCK_DURATIONS: [60, 1440, 10080, null],
  useAdminSecurity: () => ({ data: state.data, isLoading: false, isError: false }),
  useBlockIp: () => ({ mutate: state.block, isPending: false }),
  useUnblockIp: () => ({ mutate: state.unblock, isPending: false }),
}))
vi.mock('@/stores/toastStore', () => ({ toast: { success: vi.fn(), error: vi.fn() } }))

const minute = (at: number, over: Partial<SecurityMinute> = {}): SecurityMinute => ({
  at,
  requests: 40,
  throttled: 0,
  loginFailed: 0,
  blocked: 0,
  refused: 0,
  socketRefused: 0,
  ...over,
})

const overview = (over: Partial<SecurityOverview> = {}): SecurityOverview => ({
  status: 'calm',
  minutes: Array.from({ length: 60 }, (_, i) => minute(i * 60)),
  topIps: [],
  server: { memoryMb: 180, processes: 900, runQueue: 0, schedulers: 4, online: 12, uptimeSeconds: 7200 },
  blocks: [],
  myIp: '198.51.100.1',
  ...over,
})

beforeEach(async () => {
  await i18n.changeLanguage('pt-BR')
  state.data = overview()
  state.block.mockReset()
  state.unblock.mockReset()
  vi.mocked(toast.success).mockReset()
  vi.mocked(toast.error).mockReset()
})

describe('AdminSecurity', () => {
  it('says how things are, and adds up the last 5 minutes', () => {
    const minutes = overview().minutes.map((m, i) => (i >= 55 ? { ...m, loginFailed: 30 } : m))
    state.data = overview({ status: 'attack', minutes })
    render(<AdminSecurity />)
    expect(screen.getByTestId('security-status')).toHaveAttribute('data-status', 'attack')
    expect(screen.getByText('Possível ataque')).toBeInTheDocument()
    expect(screen.getByText('Senha ou código errado').nextSibling).toHaveTextContent('150')
    expect(screen.getByText('12')).toBeInTheDocument()
  })

  it('blocks an address from the list, for the time chosen; mine has no key', () => {
    state.data = overview({
      topIps: [
        { ip: '203.0.113.5', requests: 900, bad: 480, blocked: false },
        { ip: '198.51.100.1', requests: 20, bad: 0, blocked: false },
        { ip: '203.0.113.9', requests: 10, bad: 5, blocked: true },
      ],
    })
    render(<AdminSecurity />)
    const rows = screen.getAllByTestId('security-ip')
    expect(within(rows[1]).getByText('você')).toBeInTheDocument()
    expect(within(rows[1]).queryByRole('button', { name: 'Bloquear' })).toBeNull()
    expect(within(rows[2]).getByText('Bloqueado')).toBeInTheDocument()

    fireEvent.click(within(rows[0]).getByRole('button', { name: 'Bloquear' }))
    const dialog = screen.getByTestId('security-block-dialog')
    fireEvent.click(within(dialog).getByRole('button', { name: '7 dias' }))
    fireEvent.change(within(dialog).getByLabelText('Motivo (opcional)'), { target: { value: 'força bruta' } })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Bloquear' }))
    expect(state.block).toHaveBeenCalledWith({ ip: '203.0.113.5', minutes: 10080, reason: 'força bruta' }, expect.anything())
  })

  it('a refused block says why', () => {
    state.block.mockImplementation((_body, opts) => opts.onError(new Error('private_ip')))
    render(<AdminSecurity />)
    fireEvent.click(screen.getByRole('button', { name: 'Bloquear endereço' }))
    const dialog = screen.getByTestId('security-block-dialog')
    fireEvent.change(within(dialog).getByLabelText('Endereço IP'), { target: { value: '172.18.0.5' } })
    fireEvent.click(within(dialog).getByRole('button', { name: 'Bloquear' }))
    expect(toast.error).toHaveBeenCalledWith(expect.stringContaining('rede interna'))
  })

  it('lists the blocks, until when and by whom, and unblocks', () => {
    state.data = overview({ blocks: [{ ip: '203.0.113.5', until: null, reason: 'spam', blockedBy: 'Ana', at: '2026-11-29T10:00:00Z' }] })
    render(<AdminSecurity />)
    const row = screen.getByTestId('security-block')
    expect(row).toHaveTextContent('até desbloquear · por Ana · spam')
    fireEvent.click(within(row).getByRole('button', { name: 'Desbloquear' }))
    expect(state.unblock).toHaveBeenCalledWith('203.0.113.5', expect.anything())
  })
})
