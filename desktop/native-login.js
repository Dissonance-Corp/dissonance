'use strict'

// Browser-based Google sign-in (RFC 8252 loopback + PKCE). No Electron imports:
// the caller supplies "open the browser" and "redeem the code", so it is unit-testable.
const crypto = require('node:crypto')
const http = require('node:http')

const b64url = (buffer) => buffer.toString('base64url')

/** PKCE verifier (43 base64url chars), CSRF `state`, and the S256 challenge of the verifier. */
function createPkce(randomBytes = crypto.randomBytes) {
  const verifier = b64url(randomBytes(32))
  const state = b64url(randomBytes(16))
  const challenge = b64url(crypto.createHash('sha256').update(verifier).digest())
  return { verifier, state, challenge }
}

/** The system-browser URL that starts the flow on the server (see AuthController.native_request). */
function buildAuthUrl(appOrigin, { port, state, challenge }) {
  const url = new URL('/auth/desktop/google', appOrigin)
  url.searchParams.set('port', String(port))
  url.searchParams.set('state', state)
  url.searchParams.set('code_challenge', challenge)
  return url.toString()
}

/**
 * Validates the browser's request to our loopback listener.
 * Returns { ok: true, code } or { ok: false, reason } where reason is
 * 'not-found' (any other path), 'state' (forged or stale), 'denied' (Google or the
 * server reported an error) or 'no-code'. The `state` is checked first, in constant time.
 */
function parseCallback(rawUrl, expectedState) {
  let url
  try {
    url = new URL(rawUrl, 'http://127.0.0.1')
  } catch {
    return { ok: false, reason: 'not-found' }
  }
  // "//host/path" would be read as another host: only a plain path on the loopback is valid.
  if (url.host !== '127.0.0.1' || url.pathname !== '/callback') return { ok: false, reason: 'not-found' }

  const state = url.searchParams.get('state') || ''
  const a = Buffer.from(state)
  const b = Buffer.from(expectedState)
  if (a.length !== b.length || !crypto.timingSafeEqual(a, b)) return { ok: false, reason: 'state' }

  if (url.searchParams.get('error')) return { ok: false, reason: 'denied' }
  const code = url.searchParams.get('code')
  if (!code || code.length > 256) return { ok: false, reason: 'no-code' }
  return { ok: true, code }
}

const PAGE_HEADERS = {
  'Content-Type': 'text/html; charset=utf-8',
  'Content-Security-Policy': "default-src 'none'; style-src 'unsafe-inline'",
  'Referrer-Policy': 'no-referrer',
  'Cache-Control': 'no-store',
  Connection: 'close',
}

// Static text only: nothing from the request is ever put into the page.
function resultPage(ok) {
  const title = ok ? 'Tudo certo!' : 'Não foi possível entrar'
  const text = ok
    ? 'Você já pode fechar esta aba e voltar ao Dissonance.'
    : 'Volte ao Dissonance e tente entrar de novo.'
  return `<!doctype html><html lang="pt-BR"><meta charset="utf-8"><title>Dissonance</title>
<body style="margin:0;height:100vh;display:flex;align-items:center;justify-content:center;background:#1b1c20;color:#f2f3f5;font-family:system-ui,sans-serif;text-align:center">
<main><h1 style="font-size:22px;margin:0 0 8px">${title}</h1><p style="color:#b5bac1;margin:0">${text}</p></main></body></html>`
}

/**
 * One sign-in at a time. start() resolves to { ok: true } once the code was redeemed, or
 * { ok: false, reason } with reason one of: cancelled (a newer start() replaced it),
 * timeout, denied, redeem, listen, open.
 *   openExternal(url)         opens the system browser
 *   redeem({ code, verifier }) exchanges the code for a session; must throw on failure
 */
function createLoginFlow({ appOrigin, openExternal, redeem, timeoutMs = 5 * 60 * 1000, makePkce = createPkce }) {
  let active = null

  function start() {
    if (active) active.finish({ ok: false, reason: 'cancelled' })
    const pkce = makePkce()

    return new Promise((resolve) => {
      const server = http.createServer()
      let done = false
      const handle = { finish }
      const timer = setTimeout(() => finish({ ok: false, reason: 'timeout' }), timeoutMs)
      active = handle

      function finish(result) {
        if (done) return
        done = true
        clearTimeout(timer)
        if (active === handle) active = null
        server.close()
        server.closeIdleConnections()
        resolve(result)
      }

      const reply = (res, status, ok) => {
        res.writeHead(status, PAGE_HEADERS)
        res.end(ok === undefined ? '' : resultPage(ok))
      }

      server.on('request', async (req, res) => {
        if (req.method !== 'GET') return reply(res, 405)
        const parsed = parseCallback(req.url, pkce.state)
        if (!parsed.ok) {
          if (parsed.reason === 'denied') {
            reply(res, 200, false)
            return finish({ ok: false, reason: 'denied' })
          }
          return reply(res, parsed.reason === 'not-found' ? 404 : 400) // keep waiting for the real callback
        }
        try {
          await redeem({ code: parsed.code, verifier: pkce.verifier })
          reply(res, 200, true)
          finish({ ok: true })
        } catch {
          reply(res, 200, false)
          finish({ ok: false, reason: 'redeem' })
        }
      })
      server.on('error', () => finish({ ok: false, reason: 'listen' }))

      // 127.0.0.1 only, never 0.0.0.0: nothing but this machine can reach the listener.
      server.listen(0, '127.0.0.1', () => {
        const url = buildAuthUrl(appOrigin, {
          port: server.address().port,
          state: pkce.state,
          challenge: pkce.challenge,
        })
        Promise.resolve()
          .then(() => openExternal(url))
          .catch(() => finish({ ok: false, reason: 'open' }))
      })
    })
  }

  return { start }
}

module.exports = { createPkce, buildAuthUrl, parseCallback, createLoginFlow }
