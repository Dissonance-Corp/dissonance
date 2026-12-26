import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, fireEvent, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { InviteModal } from './InviteModal'

const mocks = vi.hoisted(() => ({
  createInvite: vi.fn(),
  apiFetch: vi.fn(),
  friends: [] as unknown[],
}))

vi.mock('@/hooks/useServers', () => ({
  apiFetch: mocks.apiFetch,
  useCreateInvite: () => ({ mutateAsync: mocks.createInvite, isPending: false }),
}))
vi.mock('@/hooks/useFriends', () => ({
  useFriends: () => ({ isLoading: false, data: mocks.friends }),
}))

const FRIENDS = [
  { id: 'f1', displayName: 'Ryan Sousa', username: 'ryansousa', avatarUrl: null, email: '', status: null, friendshipId: 'x', since: '' },
  { id: 'f2', displayName: 'Pedro', username: 'pedrochaves', avatarUrl: null, email: '', status: null, friendshipId: 'y', since: '' },
  { id: 'f3', displayName: 'Ponte', username: null, avatarUrl: null, email: '', status: null, friendshipId: 'z', since: '' },
]

const geral = { id: 'g', name: 'geral', type: 'text' as const, topic: null, position: 0, categoryId: null, isDefault: true }

function renderModal(canInvite = true, onClose = () => {}) {
  return render(
    <MemoryRouter initialEntries={['/app/servers/s1']}>
      <Routes>
        <Route
          path="/app/servers/:serverId"
          element={
            <InviteModal
              open
              onClose={onClose}
              serverId="s1"
              serverName="Casa"
              channel={geral}
              canInvite={canInvite}
              memberIds={['F3']}
            />
          }
        />
        <Route path="/app/dm" element={<div>Tela de amigos</div>} />
      </Routes>
    </MemoryRouter>
  )
}

describe('InviteModal', () => {
  beforeEach(() => {
    mocks.friends = FRIENDS
    mocks.createInvite.mockResolvedValue({ code: 'abc123' })
    mocks.apiFetch.mockImplementation((path: string) =>
      Promise.resolve(path === '/api/dm' ? { id: 'conv1' } : {})
    )
  })
  afterEach(() => vi.clearAllMocks())

  it('lists friends, the landing channel and the invite link', async () => {
    renderModal()

    expect(screen.getByText('Ryan Sousa')).toBeTruthy()
    expect(screen.getByText(/Os destinatários chegarão em/)).toBeTruthy()
    await waitFor(() => {
      expect((screen.getByLabelText('Link de convite') as HTMLInputElement).value).toMatch(/\/app\/invite\/abc123$/)
    })
  })

  it('filters friends by name or username', () => {
    renderModal()

    fireEvent.change(screen.getByLabelText('Buscar amigos'), { target: { value: 'chaves' } })
    expect(screen.getByText('Pedro')).toBeTruthy()
    expect(screen.queryByText('Ryan Sousa')).toBeNull()
  })

  it('sends the link by direct message and marks the friend as invited', async () => {
    renderModal()
    await waitFor(() => expect(mocks.createInvite).toHaveBeenCalled())

    const row = screen.getByText('Ryan Sousa').closest('div.flex') as HTMLElement
    const button = row.querySelector('button') as HTMLButtonElement
    await waitFor(() => expect(button.disabled).toBe(false))
    fireEvent.click(button)

    await waitFor(() => expect(button.textContent).toBe('Enviado'))
    expect(mocks.apiFetch).toHaveBeenCalledWith('/api/dm', expect.objectContaining({ body: JSON.stringify({ userId: 'f1' }) }))
    const [path, init] = mocks.apiFetch.mock.calls[1]
    expect(path).toBe('/api/dm/conv1/messages')
    expect(JSON.parse(init.body).content).toMatch(/\/app\/invite\/abc123$/)
  })

  it('does not offer to invite friends who are already members', () => {
    renderModal()

    expect(screen.getByRole('button', { name: 'Já está' })).toHaveProperty('disabled', true)
  })

  it('without friends, suggests socializing and links to the friends screen', () => {
    mocks.friends = []
    const onClose = vi.fn()
    renderModal(true, onClose)

    expect(screen.getByText(/se socializar mais/)).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'Adicionar amigos' }))

    expect(onClose).toHaveBeenCalled()
    expect(screen.getByText('Tela de amigos')).toBeTruthy()
  })

  it('shows only an explanation card when the user cannot invite', () => {
    renderModal(false)

    expect(screen.getByRole('alert').textContent).toMatch(/não pode convidar.*Gerenciar convites/)
    expect(screen.queryByLabelText('Buscar amigos')).toBeNull()
    expect(screen.queryByLabelText('Link de convite')).toBeNull()
    expect(mocks.createInvite).not.toHaveBeenCalled()
  })
})
