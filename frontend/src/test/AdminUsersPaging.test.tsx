import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import AdminPage from '@/pages/AdminPage'

vi.mock('@/components/admin/AnalyticsDashboard', () => ({ AnalyticsDashboard: () => <div>dashboard</div> }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ currentUser: { id: 'me', role: 'owner', twoFactorEnabled: true } }) }))

const person = (n: number) => ({ id: `u${n}`, displayName: `Pessoa ${n}`, role: 'member', email: `u${n}@example.com`, avatarUrl: null, insertedAt: '2026-01-01T00:00:00Z' })
const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200, headers: { 'Content-Type': 'application/json' } })

let urls: string[]
// The row after the last one tells the page it is in view.
let reveal: (() => void) | null

beforeEach(() => {
  urls = []
  reveal = null
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(private cb: IntersectionObserverCallback) {}
      observe() {
        reveal = () => this.cb([{ isIntersecting: true } as IntersectionObserverEntry], this as unknown as IntersectionObserver)
      }
      disconnect() {}
      unobserve() {}
      takeRecords() {
        return []
      }
    }
  )
  vi.spyOn(global, 'fetch').mockImplementation(async (input) => {
    const url = String(input)
    urls.push(url)
    if (!url.startsWith('/api/admin/users?')) return json({ data: [] })
    const params = new URL(url, 'http://x').searchParams
    if (params.get('q')) return json({ data: [person(99)], nextCursor: null, total: 1 })
    return params.get('after') === 'p2'
      ? json({ data: [person(3), person(4)], nextCursor: null, total: 4 })
      : json({ data: [person(1), person(2)], nextCursor: 'p2', total: 4 })
  })
})

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('AdminPage — users a page at a time', () => {
  it('loads the next page when the end of the list comes into view, and searches on the server', async () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <AdminPage />
        </MemoryRouter>
      </QueryClientProvider>
    )
    await userEvent.click(screen.getByRole('button', { name: /usuários/i }))
    expect(await screen.findByText('Pessoa 2')).toBeInTheDocument()
    expect(screen.queryByText('Pessoa 3')).not.toBeInTheDocument()
    // The tab counts everyone, not just the page.
    expect(screen.getByRole('button', { name: /usuários/i })).toHaveTextContent('4')

    await waitFor(() => expect(reveal).not.toBeNull())
    reveal!()
    expect(await screen.findByText('Pessoa 4')).toBeInTheDocument()
    expect(urls).toContain('/api/admin/users?limit=50&after=p2')
    expect(screen.queryByTestId('admin-users-more')).not.toBeInTheDocument()

    await userEvent.type(screen.getByPlaceholderText(/Buscar/), 'zé')
    expect(await screen.findByText('Pessoa 99')).toBeInTheDocument()
    expect(urls.some((u) => u.includes('q=z%C3%A9'))).toBe(true)
  })
})
