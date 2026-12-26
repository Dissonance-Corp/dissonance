/**
 * Google sign-in for the Android/iOS app (Capacitor WebView).
 *
 * Google refuses embedded WebViews, so the sign-in happens in the system browser
 * and returns to the app through the `dissonance://auth` link. Same idea as the
 * desktop app (PKCE): the link only carries a one-time code, which is redeemed
 * here, inside the WebView, at POST /auth/desktop/session so the cookie lands in
 * the WebView itself.
 *
 * The page is loaded from the server, so Capacitor injects `window.Capacitor`
 * and its plugins at runtime; nothing from `@capacitor/*` is bundled.
 */

interface PluginListenerHandle {
  remove: () => Promise<void>
}

interface CapacitorBridge {
  isNativePlatform?: () => boolean
  Plugins?: {
    Browser?: { open: (o: { url: string }) => Promise<void>; close?: () => Promise<void> }
    App?: {
      addListener: (
        event: 'appUrlOpen',
        cb: (e: { url: string }) => void,
      ) => Promise<PluginListenerHandle> | PluginListenerHandle
    }
  }
}

declare global {
  interface Window {
    Capacitor?: CapacitorBridge
  }
}

export type MobileLoginResult =
  | { ok: true }
  | { ok: false; reason: 'unavailable' | 'cancelled' | 'denied' | 'redeem' | 'timeout' }

const LOGIN_TIMEOUT_MS = 5 * 60 * 1000

/** True inside the Capacitor app (not in a regular browser, nor in the desktop app). */
export function isNativeApp(win: Pick<Window, 'Capacitor'> = window): boolean {
  return win.Capacitor?.isNativePlatform?.() === true
}

const b64url = (bytes: Uint8Array): string =>
  btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')

/** PKCE verifier (43 base64url chars), CSRF `state` and the S256 challenge of the verifier. */
export async function createPkce(
  crypto: Crypto = globalThis.crypto,
): Promise<{ verifier: string; state: string; challenge: string }> {
  const verifier = b64url(crypto.getRandomValues(new Uint8Array(32)))
  const state = b64url(crypto.getRandomValues(new Uint8Array(16)))
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))
  return { verifier, state, challenge: b64url(new Uint8Array(digest)) }
}

/** The system-browser URL that starts the flow on the server (AuthController.native_request). */
export function buildAuthUrl(origin: string, state: string, challenge: string): string {
  const url = new URL('/auth/desktop/google', origin)
  url.searchParams.set('mobile', '1')
  url.searchParams.set('state', state)
  url.searchParams.set('code_challenge', challenge)
  return url.toString()
}

/**
 * Reads the `dissonance://auth?code=&state=` link the app was opened with.
 * Returns null for any other link, for a stale/forged `state` and for an error
 * answer ('denied'), so the caller only ever sees what belongs to this sign-in.
 */
export function parseAuthLink(
  rawUrl: string,
  expectedState: string,
): { code: string } | { denied: true } | null {
  let url: URL
  try {
    url = new URL(rawUrl)
  } catch {
    return null
  }
  if (url.protocol !== 'dissonance:' || url.host !== 'auth') return null
  if (url.searchParams.get('state') !== expectedState) return null
  if (url.searchParams.get('error')) return { denied: true }
  const code = url.searchParams.get('code')
  if (!code || code.length > 256) return { denied: true }
  return { code }
}

async function redeem(origin: string, code: string, verifier: string): Promise<boolean> {
  const response = await fetch(new URL('/auth/desktop/session', origin).toString(), {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    credentials: 'include',
    body: JSON.stringify({ code, code_verifier: verifier }),
  })
  return response.status === 204
}

/** Runs one sign-in. On `{ ok: true }` the session cookie is set: reload the app. */
export async function startMobileLogin(
  win: Window = window,
  timeoutMs = LOGIN_TIMEOUT_MS,
): Promise<MobileLoginResult> {
  const plugins = win.Capacitor?.Plugins
  const browser = plugins?.Browser
  const app = plugins?.App
  if (!browser || !app) return { ok: false, reason: 'unavailable' }

  const { verifier, state, challenge } = await createPkce()

  return new Promise<MobileLoginResult>((resolve) => {
    let handle: PluginListenerHandle | undefined
    let settled = false
    const timer = setTimeout(() => finish({ ok: false, reason: 'timeout' }), timeoutMs)

    function finish(result: MobileLoginResult) {
      if (settled) return
      settled = true
      clearTimeout(timer)
      void handle?.remove()
      void browser?.close?.().catch(() => {})
      resolve(result)
    }

    Promise.resolve(
      app.addListener('appUrlOpen', ({ url }) => {
        const parsed = parseAuthLink(url, state)
        if (!parsed) return
        if ('denied' in parsed) return finish({ ok: false, reason: 'denied' })
        redeem(win.location.origin, parsed.code, verifier)
          .then((ok) => finish(ok ? { ok: true } : { ok: false, reason: 'redeem' }))
          .catch(() => finish({ ok: false, reason: 'redeem' }))
      }),
    )
      .then((h) => {
        handle = h
        if (settled) void h.remove()
        return browser.open({ url: buildAuthUrl(win.location.origin, state, challenge) })
      })
      .catch(() => finish({ ok: false, reason: 'cancelled' }))
  })
}
