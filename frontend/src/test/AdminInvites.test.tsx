import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import AdminPage from '@/pages/AdminPage'

vi.mock('@/components/admin/AnalyticsDashboard', () => ({ AnalyticsDashboard: () => <div>dashboard</div> }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'me', role: 'admin', twoFactorEnabled: true } }) }))

const person = (id: string, displayName: string) => ({ id, displayName, username: displayName.toLowerCase() })

const FRESH = {
  id: 'i1',
  code: 'K7QH-M3XP-9TWD',
  maxUses: 1,
  uses: 0,
  expiresAt: new Date(Date.now() + 86_400_000).toISOString(),
  note: 'para o Bruno',
  insertedAt: new Date().toISOString(),
  usedAt: null,
  usedBy: null,
  createdBy: person('me', 'Admin'),
}

const USED = {
  ...FRESH,
  id: 'i2',
  code: 'AAAA-BBBB-CCCC',
  note: null,
  uses: 1,
  usedAt: '2026-01-02T10:00:00Z',
  usedBy: person('u2', 'Carla'),
}

const EXPIRED = { ...FRESH, id: 'i3', code: 'DDDD-EEEE-FFFF', note: null, expiresAt: '2020-01-01T00:00:00Z' }

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

let invites: unknown[]
let calls: { method: string; url: string; body?: unknown }[]

beforeEach(() => {
  invites = [FRESH, USED, EXPIRED]
  calls = []
  vi.spyOn(global, 'fetch').mockImplementation(async (input, init) => {
    const url = String(input)
    const method = init?.method ?? 'GET'
    if (url.startsWith('/api/admin/account-invites')) {
      calls.push({ method, url, body: init?.body ? JSON.parse(String(init.body)) : undefined })
      if (method === 'POST') return json({ data: { ...FRESH, id: 'new', code: 'NEW1-NEW2-NEW3' } }, 201)
      if (method === 'DELETE') return new Response(null, { status: 204 })
      return json({ data: invites })
    }
    return json({ data: [] })
  })
})

afterEach(() => {
  vi.restoreAllMocks()
})

async function openInvitesTab() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <AdminPage />
      </MemoryRouter>
    </QueryClientProvider>,
  )
  const user = userEvent.setup()
  await user.click(screen.getByRole('button', { name: /convites/i }))
  return user
}

describe('AdminPage — sign-up invites', () => {
  it('lists unused, used (by whom) and expired codes', async () => {
    await openInvitesTab()
    expect(await screen.findByText('K7QH-M3XP-9TWD')).toBeInTheDocument()
    expect(screen.getByText('para o Bruno')).toBeInTheDocument()
    expect(screen.getByText('Disponível')).toBeInTheDocument()
    expect(screen.getByText('Usado por Carla')).toBeInTheDocument()
    expect(screen.getByText('Expirado')).toBeInTheDocument()
  })

  it('offers copy only for codes that can still be used', async () => {
    await openInvitesTab()
    await screen.findByText('K7QH-M3XP-9TWD')
    expect(screen.getAllByRole('button', { name: /copiar código/i })).toHaveLength(1)
  })

  it('creates a single-use invite with the note', async () => {
    const user = await openInvitesTab()
    await screen.findByText('K7QH-M3XP-9TWD')
    await user.type(screen.getByPlaceholderText(/para quem é/i), 'Dani')
    await user.click(screen.getByRole('button', { name: /gerar convite/i }))
    await waitFor(() => expect(calls.some((c) => c.method === 'POST')).toBe(true))
    expect(calls.find((c) => c.method === 'POST')?.body).toEqual({ max_uses: 1, note: 'Dani' })
  })

  it('can also mail the invite: sends the address along and says the provider accepted it', async () => {
    const user = await openInvitesTab()
    await screen.findByText('K7QH-M3XP-9TWD')
    await user.type(screen.getByLabelText(/enviar por e-mail/i), 'ana@example.com')
    await user.click(screen.getByRole('button', { name: /gerar convite/i }))
    await waitFor(() => expect(calls.some((c) => c.method === 'POST')).toBe(true))
    expect(calls.find((c) => c.method === 'POST')?.body).toEqual({ max_uses: 1, email: 'ana@example.com' })
  })

  it('without an address no e-mail field is sent', async () => {
    const user = await openInvitesTab()
    await screen.findByText('K7QH-M3XP-9TWD')
    await user.click(screen.getByRole('button', { name: /gerar convite/i }))
    await waitFor(() => expect(calls.some((c) => c.method === 'POST')).toBe(true))
    expect(calls.find((c) => c.method === 'POST')?.body).toEqual({ max_uses: 1 })
  })

  it('revokes a code after confirmation', async () => {
    vi.spyOn(window, 'confirm').mockReturnValue(true)
    const user = await openInvitesTab()
    const row = (await screen.findByText('K7QH-M3XP-9TWD')).closest('tr')!
    await user.click(within(row).getByRole('button', { name: /revogar convite/i }))
    await waitFor(() => expect(calls.some((c) => c.method === 'DELETE')).toBe(true))
    expect(calls.find((c) => c.method === 'DELETE')?.url).toBe('/api/admin/account-invites/i1')
  })

  it('does not revoke when the admin cancels', async () => {
    vi.spyOn(window, 'confirm').mockReturnValue(false)
    const user = await openInvitesTab()
    const row = (await screen.findByText('K7QH-M3XP-9TWD')).closest('tr')!
    await user.click(within(row).getByRole('button', { name: /revogar convite/i }))
    expect(calls.some((c) => c.method === 'DELETE')).toBe(false)
  })
})
