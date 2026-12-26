import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { SessionsSettings } from './SessionsSettings'
import { deviceLabel, type UserSession } from '@/lib/sessions'

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

const ago = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString()

let sessions: UserSession[]
let calls: { method: string; url: string }[]

beforeEach(() => {
  calls = []
  sessions = [
    { id: 's1', kind: 'browser', name: 'Chrome', os: 'Windows', createdAt: ago(600), lastSeenAt: ago(0), current: true },
    { id: 's2', kind: 'desktop', name: 'Dissonance 0.8.4', os: 'Linux', createdAt: ago(3000), lastSeenAt: ago(120), current: false },
    { id: 's3', kind: 'unknown', name: null, os: null, createdAt: ago(60 * 24 * 3), lastSeenAt: null, current: false },
  ]
  vi.spyOn(window, 'confirm').mockReturnValue(true)
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      const method = init?.method ?? 'GET'
      calls.push({ method, url })
      if (method === 'GET') return json({ data: sessions })
      if (url === '/api/me/sessions') {
        const n = sessions.filter((s) => !s.current).length
        sessions = sessions.filter((s) => s.current)
        return json({ count: n })
      }
      sessions = sessions.filter((s) => !url.endsWith(s.id))
      return new Response(null, { status: 204 })
    })
  )
})

function renderTab() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <SessionsSettings />
    </QueryClientProvider>
  )
}

describe('SessionsSettings', () => {
  it('names devices from what the server says', () => {
    expect(deviceLabel({ name: 'Chrome', os: 'Windows' }, '?')).toBe('Chrome · Windows')
    expect(deviceLabel({ name: null, os: 'Linux' }, '?')).toBe('Linux')
    expect(deviceLabel({ name: null, os: null }, 'Aparelho desconhecido')).toBe('Aparelho desconhecido')
  })

  it('this device first, the others with last use, and no sign-out on this one', async () => {
    renderTab()
    const rows = await screen.findAllByTestId('session-row')
    expect(rows).toHaveLength(3)
    expect(rows[0]).toHaveTextContent('Chrome · Windows')
    expect(rows[0]).toHaveTextContent('Ativo agora')
    expect(within(rows[0]).queryByRole('button')).toBeNull()
    expect(rows[1]).toHaveTextContent('Dissonance 0.8.4 · Linux')
    expect(rows[1]).toHaveTextContent('App para computador · Último uso: 2h')
    expect(rows[2]).toHaveTextContent('Aparelho desconhecido')
    expect(rows[2]).toHaveTextContent('Entrou: 3d')
  })

  it('signs out one device', async () => {
    const user = userEvent.setup()
    renderTab()
    const rows = await screen.findAllByTestId('session-row')
    await user.click(within(rows[1]).getByRole('button', { name: /sair/i }))
    await waitFor(() => expect(screen.getAllByTestId('session-row')).toHaveLength(2))
    expect(calls).toContainEqual({ method: 'DELETE', url: '/api/me/sessions/s2' })
  })

  it('signs out all the others after confirming', async () => {
    const user = userEvent.setup()
    renderTab()
    await user.click(await screen.findByRole('button', { name: 'Sair de todos os outros' }))
    expect(window.confirm).toHaveBeenCalledWith(expect.stringMatching(/2 aparelhos/))
    expect(calls).toContainEqual({ method: 'DELETE', url: '/api/me/sessions' })
    expect(await screen.findByText('Nenhum outro aparelho está conectado.')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Sair de todos os outros' })).toBeNull()
  })
})
