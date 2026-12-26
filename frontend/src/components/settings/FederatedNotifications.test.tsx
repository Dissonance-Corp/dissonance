import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { FederatedNotifications } from './FederatedNotifications'
import type { FederationConnection } from '@/hooks/useFederation'

let connections: FederationConnection[] = []
vi.mock('@/hooks/useFederation', () => ({ useFederationConnections: () => ({ data: connections }) }))

const apiFetch = vi.fn(async (_path: string, _init?: RequestInit) => connections)
vi.mock('@/hooks/useServers', () => ({ apiFetch: (path: string, init?: RequestInit) => apiFetch(path, init) }))

function show() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <FederatedNotifications />
    </QueryClientProvider>
  )
}

describe('FederatedNotifications (docs/federation.md section 10)', () => {
  it('lists the instances visited, and turns mentions on for one', async () => {
    connections = [
      { domain: 'b.example', name: 'Casa B', web: 'https://b.example', lastIssuedAt: '', notify: false },
      { domain: 'c.example:8443', name: null, web: 'https://c.example:8443', lastIssuedAt: '', notify: true },
    ]
    show()
    const toggles = screen.getAllByRole('switch')
    expect(toggles.map((t) => t.getAttribute('aria-checked'))).toEqual(['false', 'true'])
    expect(screen.getByText('Casa B')).toBeInTheDocument()

    fireEvent.click(toggles[0])
    await waitFor(() =>
      expect(apiFetch).toHaveBeenCalledWith(
        '/api/federation/connections/b.example',
        expect.objectContaining({ method: 'PATCH', body: JSON.stringify({ notify: true }) })
      )
    )
  })

  it('shows nothing before any instance was visited', () => {
    connections = []
    const { container } = show()
    expect(container).toBeEmptyDOMElement()
  })
})
