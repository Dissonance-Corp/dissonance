import { describe, expect, it, vi } from 'vitest'
import { buildAuthUrl, createPkce, isNativeApp, parseAuthLink, startMobileLogin } from './mobileLogin'

describe('isNativeApp', () => {
  it('is false in a regular browser', () => {
    expect(isNativeApp({} as Window)).toBe(false)
  })

  it('is true only when Capacitor says it is native', () => {
    expect(isNativeApp({ Capacitor: { isNativePlatform: () => true } } as Window)).toBe(true)
    expect(isNativeApp({ Capacitor: { isNativePlatform: () => false } } as Window)).toBe(false)
  })
})

describe('createPkce', () => {
  it('makes a 43-char verifier whose S256 hash is the challenge', async () => {
    const { verifier, state, challenge } = await createPkce()
    expect(verifier).toMatch(/^[A-Za-z0-9_-]{43}$/)
    expect(state).toMatch(/^[A-Za-z0-9_-]{22}$/)
    expect(challenge).toMatch(/^[A-Za-z0-9_-]{43}$/)

    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))
    const expected = btoa(String.fromCharCode(...new Uint8Array(digest)))
      .replace(/\+/g, '-')
      .replace(/\//g, '_')
      .replace(/=+$/, '')
    expect(challenge).toBe(expected)
  })
})

describe('buildAuthUrl', () => {
  it('asks the server for the mobile flow', () => {
    const url = new URL(buildAuthUrl('https://www.dissonance.com.br', 'st', 'ch'))
    expect(url.pathname).toBe('/auth/desktop/google')
    expect(url.searchParams.get('mobile')).toBe('1')
    expect(url.searchParams.get('state')).toBe('st')
    expect(url.searchParams.get('code_challenge')).toBe('ch')
  })
})

describe('parseAuthLink', () => {
  it('returns the code of a matching link', () => {
    expect(parseAuthLink('dissonance://auth?code=abc&state=s1', 's1')).toEqual({ code: 'abc' })
  })

  it('ignores other links and a wrong state', () => {
    expect(parseAuthLink('https://evil.example/auth?code=abc&state=s1', 's1')).toBeNull()
    expect(parseAuthLink('dissonance://other?code=abc&state=s1', 's1')).toBeNull()
    expect(parseAuthLink('dissonance://auth?code=abc&state=forged', 's1')).toBeNull()
    expect(parseAuthLink('not a url', 's1')).toBeNull()
  })

  it('reports a denied sign-in', () => {
    expect(parseAuthLink('dissonance://auth?error=access_denied&state=s1', 's1')).toEqual({ denied: true })
    expect(parseAuthLink('dissonance://auth?state=s1', 's1')).toEqual({ denied: true })
  })
})

describe('startMobileLogin', () => {
  function setup(fetchStatus = 204) {
    let onUrl: (e: { url: string }) => void = () => {}
    const remove = vi.fn().mockResolvedValue(undefined)
    const open = vi.fn().mockResolvedValue(undefined)
    const close = vi.fn().mockResolvedValue(undefined)
    const win = {
      location: { origin: 'https://www.dissonance.com.br' },
      Capacitor: {
        Plugins: {
          Browser: { open, close },
          App: {
            addListener: vi.fn(async (_e: string, cb: (e: { url: string }) => void) => {
              onUrl = cb
              return { remove }
            }),
          },
        },
      },
    } as unknown as Window
    const fetchMock = vi.fn().mockResolvedValue({ status: fetchStatus })
    vi.stubGlobal('fetch', fetchMock)
    return { win, open, close, remove, fetchMock, fire: (url: string) => onUrl({ url }) }
  }

  const stateOf = (open: ReturnType<typeof vi.fn>) =>
    new URL(open.mock.calls[0][0].url).searchParams.get('state') as string

  it('is unavailable outside the app', async () => {
    expect(await startMobileLogin({} as Window)).toEqual({ ok: false, reason: 'unavailable' })
  })

  it('opens the browser, redeems the code and signs in', async () => {
    const t = setup()
    const result = startMobileLogin(t.win)
    await vi.waitFor(() => expect(t.open).toHaveBeenCalled())

    t.fire(`dissonance://auth?code=thecode&state=${stateOf(t.open)}`)

    expect(await result).toEqual({ ok: true })
    const [url, init] = t.fetchMock.mock.calls[0]
    expect(url).toBe('https://www.dissonance.com.br/auth/desktop/session')
    expect(init.credentials).toBe('include')
    const body = JSON.parse(init.body)
    expect(body.code).toBe('thecode')
    expect(body.code_verifier).toMatch(/^[A-Za-z0-9_-]{43}$/)
    expect(t.remove).toHaveBeenCalled()
  })

  it('ignores a link with another state and keeps waiting', async () => {
    const t = setup()
    const result = startMobileLogin(t.win, 50)
    await vi.waitFor(() => expect(t.open).toHaveBeenCalled())

    t.fire('dissonance://auth?code=thecode&state=forged')

    expect(await result).toEqual({ ok: false, reason: 'timeout' })
    expect(t.fetchMock).not.toHaveBeenCalled()
  })

  it('fails when the server refuses the code', async () => {
    const t = setup(401)
    const result = startMobileLogin(t.win)
    await vi.waitFor(() => expect(t.open).toHaveBeenCalled())

    t.fire(`dissonance://auth?code=thecode&state=${stateOf(t.open)}`)

    expect(await result).toEqual({ ok: false, reason: 'redeem' })
  })

  it('fails when the user denies access', async () => {
    const t = setup()
    const result = startMobileLogin(t.win)
    await vi.waitFor(() => expect(t.open).toHaveBeenCalled())

    t.fire(`dissonance://auth?error=access_denied&state=${stateOf(t.open)}`)

    expect(await result).toEqual({ ok: false, reason: 'denied' })
    expect(t.fetchMock).not.toHaveBeenCalled()
  })
})
