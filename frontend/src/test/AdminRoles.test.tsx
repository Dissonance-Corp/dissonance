import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import AdminPage from '@/pages/AdminPage'

vi.mock('@/components/admin/AnalyticsDashboard', () => ({ AnalyticsDashboard: () => <div>dashboard</div> }))

let me: { id: string; role: string; twoFactorEnabled?: boolean }
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { twoFactorEnabled: true, ...me } }) }))

const account = (id: string, displayName: string, role: string) => ({
  id,
  displayName,
  role,
  email: `${id}@example.com`,
  avatarUrl: null,
  insertedAt: '2026-01-01T00:00:00Z',
})

const USERS = [
  account('me', 'Eu', 'owner'),
  account('o2', 'Raul', 'owner'),
  account('a', 'Ana', 'admin'),
  account('b', 'Bruno', 'staff'),
  account('c', 'Carla', 'member'),
  { ...account('d', 'Duda', 'member'), suspendedAt: '2026-11-10T12:00:00Z' },
  { ...account('f', 'Fábio', 'member'), twoFactor: true },
]

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

let calls: { method: string; url: string; body?: unknown }[]

beforeEach(() => {
  calls = []
  vi.spyOn(window, 'confirm').mockReturnValue(true)
  vi.spyOn(global, 'fetch').mockImplementation(async (input, init) => {
    const url = String(input)
    const method = init?.method ?? 'GET'
    calls.push({ method, url, body: init?.body ? JSON.parse(String(init.body)) : undefined })
    if (url.startsWith('/api/admin/users?')) return json({ data: USERS, nextCursor: null, total: USERS.length })
    if (method === 'PUT') return json({ data: { id: 'c', role: 'admin' } })
    if (url.endsWith('/suspend')) return json({ data: { id: 'x', suspendedAt: null } })
    if (url.endsWith('/2fa')) return json({ data: { id: 'f', twoFactor: false } })
    return json({ data: [] })
  })
})

afterEach(() => {
  vi.restoreAllMocks()
})

async function openUsers() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <AdminPage />
      </MemoryRouter>
    </QueryClientProvider>,
  )
  const user = userEvent.setup()
  await user.click(screen.getByRole('button', { name: /usuários/i }))
  await screen.findByText('Ana')
  return user
}

const row = (name: string) => screen.getByText(name).closest('tr') as HTMLElement

describe('AdminPage — platform roles', () => {
  it('staff see the read-only side: no sign-up tabs, no team log, no role menu', async () => {
    me = { id: 'b', role: 'staff' }
    await openUsers()

    expect(screen.queryByRole('button', { name: /convites/i })).toBeNull()
    expect(screen.queryByRole('button', { name: /registro/i })).toBeNull()
    expect(screen.queryByRole('button', { name: /papel/i })).toBeNull()
    expect(calls.some((c) => c.url.startsWith('/api/admin/account-invites') || c.url.startsWith('/api/admin/allowed-emails'))).toBe(false)
    // Staff disconnect members only.
    expect(within(row('Carla')).getByRole('button', { name: /desconectar/i })).toBeTruthy()
    expect(within(row('Ana')).queryByRole('button', { name: /desconectar/i })).toBeNull()
  })

  it('an owner makes someone an admin, and leaves the other owners alone', async () => {
    me = { id: 'me', role: 'owner' }
    const user = await openUsers()

    for (const name of ['Eu', 'Raul']) {
      expect(within(row(name)).queryByRole('button', { name: /papel/i })).toBeNull()
      expect(within(row(name)).queryByRole('button', { name: /desconectar/i })).toBeNull()
    }
    await user.click(within(row('Carla')).getByRole('button', { name: /papel/i }))
    const items = await screen.findAllByRole('menuitem')
    expect(items.map((i) => i.textContent)).toEqual(['Tornar Admin', 'Tornar Suporte'])
    await user.click(items[0])

    expect(window.confirm).toHaveBeenCalledWith(expect.stringMatching(/Carla/))
    expect(calls).toContainEqual({ method: 'PUT', url: '/api/admin/users/c/role', body: { role: 'admin' } })
  })

  it('an admin only gives Staff, and has no menu on another admin', async () => {
    me = { id: 'a', role: 'admin' }
    const user = await openUsers()

    expect(within(row('Eu')).queryByRole('button', { name: /papel/i })).toBeNull()
    await user.click(within(row('Carla')).getByRole('button', { name: /papel/i }))
    const items = await screen.findAllByRole('menuitem')
    expect(items.map((i) => i.textContent)).toEqual(['Tornar Suporte'])
  })

  it('suspends and reinstates accounts below, and marks the suspended ones', async () => {
    me = { id: 'b', role: 'staff' }
    const user = await openUsers()

    expect(within(row('Duda')).getByTestId('admin-user-suspended').textContent).toBe('Suspenso')
    expect(within(row('Duda')).queryByRole('button', { name: /desconectar/i })).toBeNull()
    expect(within(row('Ana')).queryByRole('button', { name: /suspender/i })).toBeNull()

    await user.click(within(row('Carla')).getByRole('button', { name: /suspender/i }))
    await user.click(within(row('Duda')).getByRole('button', { name: /reativar/i }))

    expect(calls).toContainEqual({ method: 'POST', url: '/api/admin/users/c/suspend', body: undefined })
    expect(calls).toContainEqual({ method: 'DELETE', url: '/api/admin/users/d/suspend', body: undefined })
  })

  it('admins turn off two-factor for someone below (lost phone); staff only see the mark', async () => {
    me = { id: 'b', role: 'staff' }
    await openUsers()
    expect(within(row('Fábio')).getByTestId('admin-user-2fa').textContent).toBe('2FA')
    expect(within(row('Fábio')).queryByTestId('admin-user-reset-2fa')).toBeNull()
  })

  it('an admin confirms before turning it off, and the call goes out', async () => {
    me = { id: 'a', role: 'admin' }
    const user = await openUsers()
    expect(within(row('Carla')).queryByTestId('admin-user-reset-2fa')).toBeNull()
    await user.click(within(row('Fábio')).getByTestId('admin-user-reset-2fa'))
    expect(window.confirm).toHaveBeenCalledWith(expect.stringMatching(/Fábio/))
    expect(calls).toContainEqual({ method: 'DELETE', url: '/api/admin/users/f/2fa', body: undefined })
  })
})

describe('AdminPage — two-factor (R9)', () => {
  it('without two-factor the panel only asks for it, and loads nothing', async () => {
    me = { id: 'a', role: 'admin', twoFactorEnabled: false }
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <AdminPage />
        </MemoryRouter>
      </QueryClientProvider>,
    )

    expect(screen.getByRole('heading', { name: 'Ative o login em dois fatores' })).toBeInTheDocument()
    expect(screen.getByTestId('two-factor-card')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: /usuários/i })).toBeNull()
    expect(calls.some((c) => c.url.startsWith('/api/admin'))).toBe(false)
  })
})
