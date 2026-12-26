'use strict'

const { session, shell } = require('electron')
const { createLoginFlow } = require('./native-login')

/**
 * Google sign-in in the system browser (Google refuses embedded browsers).
 * Returns a function that runs one sign-in and resolves to { ok } / { ok: false, reason }.
 * On success the session cookie is already in the app window's cookie jar: the
 * caller only has to (re)load the app.
 */
function createGoogleLogin(policy) {
  const flow = createLoginFlow({
    appOrigin: policy.appOrigin,
    openExternal: (url) => shell.openExternal(url),
    // Redeemed through the window's own session, so the Set-Cookie lands where the app reads it.
    redeem: async ({ code, verifier }) => {
      const response = await session.defaultSession.fetch(new URL('/auth/desktop/session', policy.appOrigin).toString(), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ code, code_verifier: verifier }),
        credentials: 'include',
      })
      if (response.status !== 204) throw new Error(`session endpoint answered ${response.status}`)
    },
  })
  return () => flow.start()
}

module.exports = { createGoogleLogin }
