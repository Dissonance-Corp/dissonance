import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import InvitePage from './InvitePage'

const mocks = vi.hoisted(() => ({
  join: vi.fn(),
  apiFetch: vi.fn(),
}))

vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ isAuthenticated: true, isLoading: false }) }))
vi.mock('@/hooks/useServers', () => ({
  apiFetch: mocks.apiFetch,
  useJoinServer: () => ({ mutateAsync: mocks.join, isPending: false }),
}))

function renderAt(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path="/app/invite/:code" element={<InvitePage />} />
        <Route path="/app/servers/:id" element={<p>in the server</p>} />
        <Route path="/app" element={<p>home</p>} />
      </Routes>
    </MemoryRouter>,
  )
}

beforeEach(() => {
  mocks.join.mockReset()
  mocks.apiFetch.mockReset()
})

describe('InvitePage', () => {
  it('shows the server and joins only when asked', async () => {
    mocks.apiFetch.mockResolvedValue({ serverName: 'Gaming Night', serverIcon: null })
    mocks.join.mockResolvedValue({ id: 's1' })
    renderAt('/app/invite/ABC')

    expect(await screen.findByText('Gaming Night')).toBeInTheDocument()
    expect(mocks.apiFetch).toHaveBeenCalledWith('/api/invites/ABC')
    expect(mocks.join).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: 'Entrar no Servidor' }))
    await waitFor(() => expect(mocks.join).toHaveBeenCalledWith('ABC'))
    expect(await screen.findByText('in the server')).toBeInTheDocument()
  })

  it('cancelling goes home without joining', async () => {
    mocks.apiFetch.mockResolvedValue({ serverName: 'Gaming Night', serverIcon: null })
    renderAt('/app/invite/ABC')

    fireEvent.click(await screen.findByRole('button', { name: 'Cancelar' }))
    expect(await screen.findByText('home')).toBeInTheDocument()
    expect(mocks.join).not.toHaveBeenCalled()
  })

  it('an invite that is gone goes home', async () => {
    mocks.apiFetch.mockRejectedValue(new Error('invite expired or exhausted'))
    renderAt('/app/invite/OLD')
    expect(await screen.findByText('home')).toBeInTheDocument()
    expect(mocks.join).not.toHaveBeenCalled()
  })

  it('shows an icon only when it is stored here', async () => {
    mocks.apiFetch.mockResolvedValue({ serverName: 'X', serverIcon: 'https://tracker.example/i.png' })
    const { container } = renderAt('/app/invite/ABC')
    await screen.findByText('X')
    expect(container.querySelector('img[src^="https://tracker"]')).toBeNull()
  })
})
