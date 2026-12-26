import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, waitFor } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import FederationGoPage from './FederationGoPage'
import { rememberJoinAsked } from '@/lib/guestSession'

// An instance the person already visits: the page goes there on its own, with no click.
vi.mock('@/hooks/useFederation', async (orig) => ({
  ...(await orig<typeof import('@/hooks/useFederation')>()),
  useFederationConnections: () => ({ data: [{ domain: 'b.example', web: 'https://b.example' }], isLoading: false }),
}))

// jsdom's location.replace can't be replaced; spy on its implementation object instead.
function spyLocationReplace() {
  const loc = window.location as unknown as Record<symbol, { replace: (u: string) => void }>
  const impl = Object.getOwnPropertySymbols(loc).map((s) => loc[s]).find((v) => v && typeof v.replace === 'function')
  if (!impl) throw new Error('could not reach jsdom Location impl')
  return vi.spyOn(impl, 'replace').mockImplementation(() => {})
}

let replace: ReturnType<typeof spyLocationReplace>

beforeEach(() => {
  replace = spyLocationReplace()
  vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({ token: 't', web: 'https://b.example' }), { status: 200 })))
  window.history.replaceState(null, '', '/app/federation/go?to=b.example&join=EVIL')
})

afterEach(() => {
  replace.mockRestore()
  vi.unstubAllGlobals()
  localStorage.clear()
  window.history.replaceState(null, '', '/')
})

async function arrival() {
  render(
    <MemoryRouter>
      <FederationGoPage />
    </MemoryRouter>,
  )
  await waitFor(() => expect(replace).toHaveBeenCalled())
  const url = new URL(String(replace.mock.calls[0][0]))
  expect(url.origin + url.pathname).toBe('https://b.example/app/guest')
  return new URLSearchParams(url.hash.slice(1))
}

describe('FederationGoPage', () => {
  it('a link alone does not carry the invite to be used: the instance asks first', async () => {
    // Any site can send a signed-in person to /app/federation/go?…&join=<code>.
    const hash = await arrival()
    expect(hash.get('join')).toBeNull()
    expect(hash.get('asked')).toBeNull()
    expect(hash.get('path')).toBe('/app/invite/EVIL')
  })

  it('joins at once when the person asked for that invite in "join a server" here', async () => {
    rememberJoinAsked('B.example', 'EVIL')
    const hash = await arrival()
    expect(hash.get('join')).toBe('EVIL')
    expect(hash.get('asked')).toBe('1')
  })

  it('another invite than the one asked for still asks', async () => {
    rememberJoinAsked('b.example', 'OTHER')
    const hash = await arrival()
    expect(hash.get('join')).toBeNull()
    expect(hash.get('path')).toBe('/app/invite/EVIL')
  })
})
