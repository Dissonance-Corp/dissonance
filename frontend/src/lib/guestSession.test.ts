import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const SESSION = {
  token: 'guest-token',
  expiresAt: '2030-01-01T00:00:00Z',
  userId: 'u1',
  homeDomain: 'b.example',
  homeWeb: 'https://www.b.example',
}

describe('guest tab', () => {
  let calls: { url: string; init?: RequestInit }[]

  beforeEach(() => {
    vi.resetModules()
    sessionStorage.clear()
    calls = []
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        calls.push({ url: String(input), init })
        return new Response('{}', { status: 200 })
      }),
    )
  })

  afterEach(() => {
    vi.unstubAllGlobals()
    sessionStorage.clear()
  })

  it('reads only a well-formed session', async () => {
    const { guestSession, isGuestTab, startGuestSession } = await import('./guestSession')
    expect(isGuestTab()).toBe(false)
    startGuestSession({ ...SESSION, homeWeb: 'javascript:alert(1)' })
    expect(guestSession()).toBeNull()
    startGuestSession(SESSION)
    expect(guestSession()?.homeDomain).toBe('b.example')
  })

  it("sends the token, without cookies, to this instance's API only", async () => {
    const { installGuestAuth, startGuestSession } = await import('./guestSession')
    startGuestSession(SESSION)
    installGuestAuth()

    await fetch('/api/servers', { credentials: 'include' })
    await fetch('https://elsewhere.example/api/servers')
    await fetch('/assets/logo.png')

    const [api, other, asset] = calls
    expect(new Headers(api.init?.headers).get('Authorization')).toBe('Bearer guest-token')
    expect(api.init?.credentials).toBe('omit')
    expect(other.init?.headers).toBeUndefined()
    expect(asset.init?.headers).toBeUndefined()
  })

  it('tells the app when the session is refused', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{}', { status: 401 })))
    const { installGuestAuth, startGuestSession, GUEST_ENDED_EVENT } = await import('./guestSession')
    startGuestSession(SESSION)
    installGuestAuth()
    const ended = vi.fn()
    window.addEventListener(GUEST_ENDED_EVENT, ended)
    await fetch('/api/me')
    expect(ended).toHaveBeenCalledTimes(1)
    window.removeEventListener(GUEST_ENDED_EVENT, ended)
  })

  it('goes back only to paths of this app', async () => {
    const { safeAppPath, renewUrl } = await import('./guestSession')
    expect(safeAppPath('/app/servers/1')).toBe('/app/servers/1')
    expect(safeAppPath('/app')).toBe('/app')
    expect(safeAppPath('//evil.example/app')).toBeNull()
    expect(safeAppPath('https://evil.example/app')).toBeNull()
    expect(safeAppPath('/application')).toBeNull()
    expect(safeAppPath(null)).toBeNull()

    const url = new URL(renewUrl(SESSION, '/app/servers/1'))
    expect(url.origin).toBe('https://www.b.example')
    expect(url.pathname).toBe('/app/federation/go')
    expect(url.searchParams.get('path')).toBe('/app/servers/1')
  })
})

describe('invites of other instances', () => {
  it('is a link whose host is not this web app', async () => {
    const { foreignInvite } = await import('@/hooks/useFederation')
    expect(foreignInvite('https://www.Other.example/app/invite/AbC')).toEqual({ host: 'other.example', code: 'AbC' })
    expect(foreignInvite('http://localhost:5174/app/invite/xyz/')).toEqual({ host: 'localhost:5174', code: 'xyz' })
    expect(foreignInvite(`${window.location.origin}/app/invite/abc`)).toBeNull()
    expect(foreignInvite('abc123')).toBeNull()
  })
})
