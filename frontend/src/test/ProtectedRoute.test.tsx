import { describe, it, expect, vi, afterEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { AuthProvider } from '@/hooks/useAuth'
import ProtectedRoute from '@/components/layout/ProtectedRoute'

function makeWrapper(initialPath: string) {
  return function Wrapper({ children }: { children: React.ReactNode }) {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    return (
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={[initialPath]}>
          <AuthProvider>{children}</AuthProvider>
        </MemoryRouter>
      </QueryClientProvider>
    )
  }
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('ProtectedRoute', () => {
  it('shows loading state while auth is being resolved', () => {
    // fetch never resolves â†’ stays in loading state
    vi.spyOn(global, 'fetch').mockReturnValue(new Promise(() => {}))

    const Wrapper = makeWrapper('/app')
    render(
      <Wrapper>
        <Routes>
          <Route
            path="/app"
            element={
              <ProtectedRoute>
                <div>Protected content</div>
              </ProtectedRoute>
            }
          />
          <Route path="/" element={<div>Home page</div>} />
        </Routes>
      </Wrapper>
    )

    expect(screen.getByText(/carregando/i)).toBeInTheDocument()
    expect(screen.queryByText('Protected content')).not.toBeInTheDocument()
  })

  it('redirects to /app when unauthenticated', async () => {
    vi.spyOn(global, 'fetch').mockResolvedValue(new Response(null, { status: 401 }))

    const Wrapper = makeWrapper('/app/admin')
    render(
      <Wrapper>
        <Routes>
          <Route
            path="/app/admin"
            element={
              <ProtectedRoute>
                <div>Protected content</div>
              </ProtectedRoute>
            }
          />
          <Route path="/app" element={<div>Home page</div>} />
        </Routes>
      </Wrapper>
    )

    await waitFor(() => {
      expect(screen.getByText('Home page')).toBeInTheDocument()
    })
    expect(screen.queryByText('Protected content')).not.toBeInTheDocument()
  })

  it('shows the guest page at /app when unauthenticated', async () => {
    vi.spyOn(global, 'fetch').mockResolvedValue(new Response(null, { status: 401 }))

    const Wrapper = makeWrapper('/app/')
    render(
      <Wrapper>
        <Routes>
          <Route
            path="/app"
            element={
              <ProtectedRoute guest={<div>Landing</div>}>
                <div>Protected content</div>
              </ProtectedRoute>
            }
          />
        </Routes>
      </Wrapper>
    )

    await waitFor(() => {
      expect(screen.getByText('Landing')).toBeInTheDocument()
    })
    expect(screen.queryByText('Protected content')).not.toBeInTheDocument()
  })

  it('sends guests on deeper paths back to /app', async () => {
    vi.spyOn(global, 'fetch').mockResolvedValue(new Response(null, { status: 401 }))

    const Wrapper = makeWrapper('/app/servers/s1')
    render(
      <Wrapper>
        <Routes>
          <Route
            path="/app"
            element={
              <ProtectedRoute guest={<div>Landing</div>}>
                <div>Protected content</div>
              </ProtectedRoute>
            }
          >
            <Route path="servers/:serverId" element={null} />
          </Route>
        </Routes>
      </Wrapper>
    )

    await waitFor(() => {
      expect(screen.getByText('Landing')).toBeInTheDocument()
    })
  })

  it('renders children when authenticated', async () => {
    vi.spyOn(global, 'fetch').mockResolvedValue(
      new Response(
        JSON.stringify({
          data: {
            id: '1',
            email: 'user@example.com',
            displayName: 'User',
            avatarUrl: null,
            status: 'online',
            role: 'member',
          },
        }),
        { status: 200, headers: { 'Content-Type': 'application/json' } }
      )
    )

    const Wrapper = makeWrapper('/app')
    render(
      <Wrapper>
        <Routes>
          <Route
            path="/app"
            element={
              <ProtectedRoute>
                <div>Protected content</div>
              </ProtectedRoute>
            }
          />
          <Route path="/" element={<div>Home page</div>} />
        </Routes>
      </Wrapper>
    )

    await waitFor(() => {
      expect(screen.getByText('Protected content')).toBeInTheDocument()
    })
    expect(screen.queryByText('Home page')).not.toBeInTheDocument()
  })
})
