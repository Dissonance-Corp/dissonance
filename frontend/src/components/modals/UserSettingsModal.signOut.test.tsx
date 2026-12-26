import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import { UserSettingsModal } from './UserSettingsModal'

const auth = vi.hoisted(() => ({ logout: vi.fn(async () => undefined) }))

vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({
    currentUser: { id: 'u1', displayName: 'Ana', username: 'ana', email: 'ana@example.com', status: 'online', role: 'member' },
    logout: auth.logout,
    updateUser: vi.fn(),
  }),
}))

beforeEach(() => {
  auth.logout.mockClear()
  vi.spyOn(global, 'fetch').mockImplementation(async () => new Response(JSON.stringify({ data: [] }), { headers: { 'Content-Type': 'application/json' } }))
})

afterEach(() => vi.restoreAllMocks())

function open(onClose = vi.fn()) {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MemoryRouter>
        <UserSettingsModal open onClose={onClose} />
      </MemoryRouter>
    </QueryClientProvider>
  )
  return onClose
}

describe('UserSettingsModal — signing out', () => {
  it('asks first, and stays when the person says no', async () => {
    const ask = vi.spyOn(window, 'confirm').mockReturnValue(false)
    const onClose = open()
    await userEvent.click(screen.getAllByRole('button', { name: /settings\.signOut|Sair da Conta/i })[0])
    expect(ask).toHaveBeenCalledTimes(1)
    expect(auth.logout).not.toHaveBeenCalled()
    expect(onClose).not.toHaveBeenCalled()
  })

  it('signs out once confirmed', async () => {
    vi.spyOn(window, 'confirm').mockReturnValue(true)
    const onClose = open()
    await userEvent.click(screen.getAllByRole('button', { name: /settings\.signOut|Sair da Conta/i })[0])
    expect(auth.logout).toHaveBeenCalledTimes(1)
    expect(onClose).toHaveBeenCalled()
  })
})
