/**
 * A guest tab (docs/federation.md 7.4): this instance's web app, used by someone whose account
 * lives on another instance. Their home sends them here with a one-time identity token
 * (`pages/GuestArrivePage`), which becomes a guest session of 24 hours.
 *
 * The session token is kept in this tab only (sessionStorage) and sent as
 * `Authorization: Bearer` on this instance's own API, never with cookies: `installGuestAuth`
 * adds it to every `fetch` and `XMLHttpRequest`, so the rest of the app works unchanged. The
 * socket uses `/socket/guest` with the same token (`lib/socket`). To renew it, or after it
 * ends, the person goes back through their home (`renewUrl`).
 */

const KEY = 'dissonance.guest'

export interface GuestSession {
  token: string
  expiresAt: string
  userId: string
  /** The person's home instance (`b.example`) and where its web app runs. */
  homeDomain: string
  homeWeb: string
}

/** Fired when this instance stops taking the session (it ended or was revoked). */
export const GUEST_ENDED_EVENT = 'dissonance-guest-ended'

export function guestSession(): GuestSession | null {
  try {
    const raw = sessionStorage.getItem(KEY)
    if (!raw) return null
    const s = JSON.parse(raw) as Partial<GuestSession>
    if (typeof s.token !== 'string' || typeof s.homeWeb !== 'string' || typeof s.homeDomain !== 'string') return null
    if (!/^https?:\/\/[^/]+$/.test(s.homeWeb)) return null
    return s as GuestSession
  } catch {
    return null
  }
}

export const isGuestTab = () => guestSession() !== null

export function startGuestSession(s: GuestSession) {
  try {
    sessionStorage.setItem(KEY, JSON.stringify(s))
  } catch {
    // Without storage the tab can't keep the session: the arrival page says so.
  }
}

export function endGuestSession() {
  try {
    sessionStorage.removeItem(KEY)
  } catch {
    // nothing kept
  }
}

/** This web app's host, as an invite link shows it: what the home resolves to this instance. */
export const hereHost = () => window.location.host.toLowerCase().replace(/^www\./, '')

/** The home's page that gives a new identity token for this instance and sends the person back. */
export function renewUrl(s: GuestSession, path = window.location.pathname) {
  const q = new URLSearchParams({ to: hereHost(), path })
  return `${s.homeWeb}/app/federation/go?${q}`
}

/** A path inside this app to go to after arriving: `/app…` only, never another site. */
export function safeAppPath(path: string | null | undefined): string | null {
  if (!path || !/^\/app(\/|$)/.test(path) || path.startsWith('//') || path.includes('\\')) return null
  return path
}

// This instance's API: where the guest token goes.
function ours(url: string): boolean {
  try {
    const u = new URL(url, window.location.href)
    return u.origin === window.location.origin && (u.pathname.startsWith('/api/') || u.pathname.startsWith('/auth/'))
  } catch {
    return false
  }
}

let installed = false

/** In a guest tab: every call to this instance's API carries the guest token, and no cookie. */
export function installGuestAuth() {
  if (installed || typeof window === 'undefined' || !isGuestTab()) return
  installed = true

  const baseFetch = window.fetch.bind(window)
  window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
    const s = guestSession()
    if (!s || !ours(url)) return baseFetch(input, init)
    const headers = new Headers(init?.headers ?? (input instanceof Request ? input.headers : undefined))
    headers.set('Authorization', `Bearer ${s.token}`)
    return baseFetch(input, { ...init, headers, credentials: 'omit' }).then((res) => {
      if (res.status === 401) window.dispatchEvent(new Event(GUEST_ENDED_EVENT))
      return res
    })
  }

  // Uploads use XMLHttpRequest (for their progress).
  const open = XMLHttpRequest.prototype.open
  const send = XMLHttpRequest.prototype.send
  const urls = new WeakMap<XMLHttpRequest, string>()
  XMLHttpRequest.prototype.open = function (this: XMLHttpRequest, method: string, url: string | URL, ...rest: unknown[]) {
    urls.set(this, String(url))
    return (open as (...args: unknown[]) => void).call(this, method, url, ...rest)
  } as typeof XMLHttpRequest.prototype.open
  XMLHttpRequest.prototype.send = function (this: XMLHttpRequest, body?: Document | XMLHttpRequestBodyInit | null) {
    const s = guestSession()
    if (s && ours(urls.get(this) ?? '')) {
      this.withCredentials = false
      this.setRequestHeader('Authorization', `Bearer ${s.token}`)
    }
    return send.call(this, body)
  }
}

/**
 * A join of another instance's server that the person asked for here, in "join a server"
 * (`ServerSidebar`), and the home's `/app/federation/go` then carries out without asking again.
 * Kept in this origin's storage, which no other site can write: a link alone, with `join` in
 * it, never counts as asked, so the other instance shows the server and asks first.
 */
const JOIN_KEY = 'dissonance.federationJoin'
const JOIN_MAX_AGE_MS = 2 * 60 * 1000

export function rememberJoinAsked(to: string, join: string) {
  try {
    localStorage.setItem(JOIN_KEY, JSON.stringify({ to: to.toLowerCase(), join, at: Date.now() }))
  } catch {
    // Without storage the other instance asks once more: nothing lost.
  }
}

export function joinWasAsked(to: string, join: string): boolean {
  try {
    const s = JSON.parse(localStorage.getItem(JOIN_KEY) ?? 'null') as { to?: string; join?: string; at?: number } | null
    return !!s && s.to === to.toLowerCase() && s.join === join && typeof s.at === 'number' && Date.now() - s.at < JOIN_MAX_AGE_MS
  } catch {
    return false
  }
}
