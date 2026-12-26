import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react'
import i18n from '@/i18n'
import { AdminServers } from './AdminServers'
import type { AdminServer } from '@/hooks/useAdmin'

const state = vi.hoisted(() => ({
  servers: [] as AdminServer[],
  queries: [] as string[],
  enter: vi.fn(),
  leave: vi.fn(),
  navigate: vi.fn(),
}))

vi.mock('@/hooks/useAdmin', () => ({
  useAdminServers: (query: string) => {
    state.queries.push(query)
    return { data: state.servers, isLoading: false, isFetching: false }
  },
  useEnterServerHidden: () => ({ mutateAsync: state.enter, isPending: false }),
  useLeaveServerHidden: () => ({ mutateAsync: state.leave, isPending: false }),
}))
vi.mock('react-router-dom', () => ({ useNavigate: () => state.navigate }))
vi.mock('@/stores/toastStore', () => ({ toast: { success: vi.fn(), error: vi.fn() } }))

const server = (overrides: Partial<AdminServer> = {}): AdminServer => ({
  id: 's1',
  name: 'Casa Azul',
  iconUrl: null,
  owner: { id: 'u1', displayName: 'Dona' },
  memberCount: 3,
  inside: null,
  channels: [
    { id: 'c-geral', name: 'geral', type: 'text', isDefault: true },
    { id: 'c-secreta', name: 'jogatina-secreta', type: 'text', isDefault: false },
    { id: 'c-voz', name: 'Voz secreta', type: 'voice', isDefault: false },
  ],
  ...overrides,
})

beforeEach(async () => {
  await i18n.changeLanguage('pt-BR')
  state.servers = []
  state.queries = []
  state.enter.mockReset().mockResolvedValue({ serverId: 's1', inside: 'hidden' })
  state.leave.mockReset().mockResolvedValue(undefined)
  state.navigate.mockReset()
})

describe('AdminServers', () => {
  it('lists servers with their owner and member count', () => {
    state.servers = [server()]
    render(<AdminServers />)
    const row = screen.getByTestId('admin-server')
    expect(within(row).getByText('Casa Azul')).toBeTruthy()
    expect(within(row).getByText('Dona')).toBeTruthy()
    expect(within(row).getByText('3 membros')).toBeTruthy()
  })

  it('searches after a pause and shows the channels that match', async () => {
    state.servers = [server()]
    render(<AdminServers />)
    fireEvent.change(screen.getByPlaceholderText('Servidor ou canal…'), { target: { value: 'secreta' } })
    await waitFor(() => expect(state.queries).toContain('secreta'))
    expect(await screen.findByText('jogatina-secreta')).toBeTruthy()
    expect(screen.getByText('Voz secreta')).toBeTruthy()
    expect(screen.queryByText('geral')).toBeNull()
  })

  it('enters hidden and opens the default channel', async () => {
    state.servers = [server()]
    render(<AdminServers />)
    fireEvent.click(screen.getByRole('button', { name: /Entrar oculto/ }))
    await waitFor(() => expect(state.enter).toHaveBeenCalledWith('s1'))
    expect(state.navigate).toHaveBeenCalledWith('/app/servers/s1/channels/c-geral')
  })

  it('opens a matching channel directly', async () => {
    state.servers = [server()]
    render(<AdminServers />)
    fireEvent.change(screen.getByPlaceholderText('Servidor ou canal…'), { target: { value: 'jogatina' } })
    fireEvent.click(await screen.findByText('jogatina-secreta'))
    await waitFor(() => expect(state.navigate).toHaveBeenCalledWith('/app/servers/s1/channels/c-secreta'))
  })

  it('inside hidden: opens without entering again, and offers to leave', async () => {
    state.servers = [server({ inside: 'hidden' })]
    render(<AdminServers />)
    expect(screen.getByText('Você está dentro, oculto')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: /Abrir/ }))
    expect(state.enter).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: /Sair/ }))
    await waitFor(() => expect(state.leave).toHaveBeenCalledWith('s1'))
  })

  it('a server where I am a regular member offers no "leave" here', () => {
    state.servers = [server({ inside: 'member' })]
    render(<AdminServers />)
    expect(screen.getByText('Você é membro')).toBeTruthy()
    expect(screen.queryByRole('button', { name: /Sair/ })).toBeNull()
  })
})
