import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, waitFor } from '@testing-library/react'
import GuestArrivePage from './GuestArrivePage'
import { endGuestSession } from '@/lib/guestSession'

// jsdom's location.replace can't be replaced; spy on its implementation object instead.
function spyLocationReplace() {
  const loc = window.location as unknown as Record<symbol, { replace: (u: string) => void }>
  const impl = Object.getOwnPropertySymbols(loc).map((s) => loc[s]).find((v) => v && typeof v.replace === 'function')
  if (!impl) throw new Error('could not reach jsdom Location impl')
  return vi.spyOn(impl, 'replace').mockImplementation(() => {})
}

let replace: ReturnType<typeof spyLocationReplace>
const fetchMock = vi.fn()

beforeEach(() => {
  replace = spyLocationReplace()
  fetchMock.mockReset()
  fetchMock.mockImplementation(async (url: string) => {
    if (url === '/api/federation/guest-session') {
      return new Response(
        JSON.stringify({
          token: 'guest-bearer',
          expiresAt: '2099-01-01T00:00:00Z',
          user: { id: 'g1', homeDomain: 'a.example' },
          homeWeb: 'https://a.example',
        }),
        { status: 200 },
      )
    }
    if (url === '/api/servers/join') return new Response(JSON.stringify({ data: { id: 's1' } }), { status: 200 })
    return new Response('{}', { status: 404 })
  })
  vi.stubGlobal('fetch', fetchMock)
})

afterEach(() => {
  replace.mockRestore()
  vi.unstubAllGlobals()
  endGuestSession()
  window.history.replaceState(null, '', '/')
})

const joins = () => fetchMock.mock.calls.filter(([u]) => u === '/api/servers/join')

describe('GuestArrivePage', () => {
  it('an invite the person did not ask for at home goes to the invite page, without joining', async () => {
    window.history.replaceState(null, '', '/app/guest#token=t1&join=EVIL')
    render(<GuestArrivePage />)
    await waitFor(() => expect(replace).toHaveBeenCalledWith('/app/invite/EVIL'))
    expect(fetchMock.mock.calls.map(([u]) => u)).toContain('/api/federation/guest-session')
    expect(joins()).toEqual([])
  })

  it('joins at once when home says the person asked', async () => {
    window.history.replaceState(null, '', '/app/guest#token=t2&join=CODE&asked=1')
    render(<GuestArrivePage />)
    await waitFor(() => expect(replace).toHaveBeenCalledWith('/app/servers/s1'))
    expect(joins().map(([, init]) => init?.body)).toEqual([JSON.stringify({ code: 'CODE' })])
  })
})
