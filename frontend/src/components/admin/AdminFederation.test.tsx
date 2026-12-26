import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, waitFor, within } from '@testing-library/react'
import i18n from '@/i18n'
import { AdminFederation } from './AdminFederation'
import { federationReason } from '@/lib/federationReasons'
import type { FederationOverview, FederationPeer } from '@/hooks/useAdmin'
import { toast } from '@/stores/toastStore'

const state = vi.hoisted(() => ({
  data: undefined as FederationOverview | undefined,
  add: vi.fn(),
  update: vi.fn(),
  remove: vi.fn(),
  ping: vi.fn(),
  rotate: vi.fn(),
}))

vi.mock('@/hooks/useAdmin', () => ({
  useAdminFederation: () => ({ data: state.data, isLoading: false }),
  useAddFederationPeer: () => ({ mutateAsync: state.add, isPending: false }),
  useUpdateFederationPeer: () => ({ mutateAsync: state.update, isPending: false }),
  useRemoveFederationPeer: () => ({ mutateAsync: state.remove, isPending: false }),
  usePingFederationPeer: () => ({ mutateAsync: state.ping, isPending: false }),
  useRotateFederationKey: () => ({ mutateAsync: state.rotate, isPending: false }),
}))
vi.mock('@/stores/toastStore', () => ({ toast: { success: vi.fn(), error: vi.fn() } }))

const peer = (overrides: Partial<FederationPeer> = {}): FederationPeer => ({
  domain: 'amigos.example',
  status: 'allowed',
  pausedReason: null,
  name: 'Amigos',
  software: { name: 'dissonance', version: '0.1.0' },
  fingerprints: ['be17 984f 2566 831d'],
  pinnedFingerprint: null,
  lastSeenAt: null,
  cardFetchedAt: null,
  unreachableSince: null,
  lastError: null,
  pending: 0,
  addedAt: '2026-11-17T10:00:00Z',
  ...overrides,
})

const overview = (peers: FederationPeer[] = []): FederationOverview => ({
  mode: 'allowlist',
  domain: 'dissonance.test',
  key: { id: 'k1', fingerprint: 'f9e5 4356 476c fc7e', createdAt: '2026-11-17T10:00:00Z' },
  peers,
})

beforeEach(async () => {
  await i18n.changeLanguage('pt-BR')
  state.data = overview()
  for (const fn of [state.add, state.update, state.remove, state.ping, state.rotate]) fn.mockReset()
  vi.mocked(toast.success).mockReset()
  vi.mocked(toast.error).mockReset()
  vi.spyOn(window, 'confirm').mockReturnValue(true)
})

describe('AdminFederation', () => {
  it('says how to turn federation on while it is off', () => {
    state.data = { ...overview(), mode: 'off', key: null }
    render(<AdminFederation />)
    expect(screen.getByTestId('federation-off').textContent).toContain('FEDERATION=allowlist')
    expect(screen.queryByText('Adicionar')).toBeNull()
  })

  it('shows this instance: domain, who it talks to, and the key fingerprint', () => {
    render(<AdminFederation />)
    expect(screen.getByText('dissonance.test')).toBeTruthy()
    expect(screen.getByText('Só as instâncias adicionadas aqui')).toBeTruthy()
    expect(screen.getByTestId('federation-fingerprint').textContent).toBe('f9e5 4356 476c fc7e')
  })

  it('adds an instance with the fingerprint its team gave', async () => {
    state.add.mockResolvedValue({ peer: peer() })
    render(<AdminFederation />)
    fireEvent.change(screen.getByLabelText('Domínio da outra instância (chat.exemplo.com)'), { target: { value: 'amigos.example' } })
    fireEvent.change(screen.getByLabelText('Impressão digital da chave dela (opcional, recomendado)'), { target: { value: 'be17 984f' } })
    fireEvent.click(screen.getByText('Adicionar'))
    await waitFor(() => expect(state.add).toHaveBeenCalledWith({ domain: 'amigos.example', fingerprint: 'be17 984f' }))
    expect(toast.success).toHaveBeenCalledWith('amigos.example adicionada')
  })

  it('a refused addition says why, in words', async () => {
    state.add.mockRejectedValue(new Error('invalid_domain'))
    render(<AdminFederation />)
    fireEvent.change(screen.getByLabelText('Domínio da outra instância (chat.exemplo.com)'), { target: { value: 'not a domain' } })
    fireEvent.click(screen.getByText('Adicionar'))
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith('Não deu para adicionar a instância', 'Isso não é um domínio válido'))
  })

  it('lists instances; tests a connection and tells the result', async () => {
    state.data = overview([peer({ lastSeenAt: '2026-11-17T10:05:00Z', pending: 2 })])
    state.ping.mockResolvedValueOnce({ ok: true, status: 200 }).mockResolvedValueOnce({ ok: false, status: 403, error: 'not_allowed' })
    render(<AdminFederation />)
    const row = screen.getByTestId('federation-peer')
    expect(within(row).getByText('Permitida')).toBeTruthy()
    expect(within(row).getByText('Esperando entrega: 2')).toBeTruthy()

    fireEvent.click(within(row).getByText('Testar conexão'))
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith('amigos.example aceitou um pedido assinado'))
    fireEvent.click(within(row).getByText('Testar conexão'))
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith('amigos.example não aceitou', 'Ela ainda não adicionou esta instância'),
    )
  })

  it('a key changed without a signature is shown as a warning, with a way to trust it', async () => {
    state.data = overview([peer({ status: 'paused', pausedReason: 'key_changed' })])
    render(<AdminFederation />)
    const row = screen.getByTestId('federation-peer')
    expect(within(row).getByText('Chave mudou')).toBeTruthy()
    expect(within(row).getByText(/reinstalação ou um ataque/)).toBeTruthy()
    // Not "Allow": a changed key is trusted on purpose, never by unpausing.
    expect(within(row).queryByText('Permitir')).toBeNull()

    fireEvent.click(within(row).getByText('Confiar na chave nova'))
    await waitFor(() => expect(state.update).toHaveBeenCalledWith({ domain: 'amigos.example', trustNewKey: true }))
  })

  it('blocks and removes, after confirming the removal', async () => {
    state.data = overview([peer()])
    render(<AdminFederation />)
    const row = screen.getByTestId('federation-peer')
    fireEvent.click(within(row).getByText('Bloquear'))
    await waitFor(() => expect(state.update).toHaveBeenCalledWith({ domain: 'amigos.example', status: 'blocked' }))
    fireEvent.click(within(row).getByLabelText('Remover'))
    await waitFor(() => expect(state.remove).toHaveBeenCalledWith('amigos.example'))
    expect(window.confirm).toHaveBeenCalled()
  })

  it('names network failures in one sentence and leaves unknown codes as they are', () => {
    const t = (k: string) => i18n.t(k)
    const exists = (k: string) => i18n.exists(k)
    expect(federationReason(t, exists, 'nxdomain')).toBe('Não deu para alcançá-la')
    expect(federationReason(t, exists, 'http_503')).toBe('Não deu para alcançá-la')
    expect(federationReason(t, exists, 'fingerprint_mismatch')).toBe('A chave dela não confere com a impressão digital informada')
    expect(federationReason(t, exists, 'something_new')).toBe('something_new')
    expect(federationReason(t, exists, null)).toBe('')
  })
})
