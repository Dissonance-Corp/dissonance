import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { BlockedSettings } from './BlockedSettings'
import type { BlockedUser } from '@/hooks/useBlocks'

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

let blocks: BlockedUser[]
let calls: { method: string; url: string }[]

beforeEach(() => {
  calls = []
  blocks = [
    { userId: 'b', displayName: 'Bruno', username: 'bruno', avatarUrl: null, blockedAt: new Date(Date.now() - 3 * 3600_000).toISOString() },
  ]
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      const method = init?.method ?? 'GET'
      calls.push({ method, url })
      if (url === '/api/me/blocks') return json({ data: blocks })
      if (method === 'DELETE') {
        blocks = []
        return json({ data: { userId: 'b', blocked: false } })
      }
      return json({ data: [] })
    })
  )
})

function renderTab() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={qc}>
      <BlockedSettings />
    </QueryClientProvider>
  )
}

describe('BlockedSettings', () => {
  it('lists who I blocked and unblocks without asking', async () => {
    const user = userEvent.setup()
    renderTab()
    const row = await screen.findByTestId('blocked-row')
    expect(row).toHaveTextContent('Bruno')
    expect(row).toHaveTextContent('@bruno · Bloqueado: 3h')
    await user.click(within(row).getByRole('button', { name: 'Desbloquear' }))
    expect(calls).toContainEqual({ method: 'DELETE', url: '/api/users/b/block' })
    await waitFor(() => expect(screen.getByText('Você não bloqueou ninguém.')).toBeInTheDocument())
  })
})
