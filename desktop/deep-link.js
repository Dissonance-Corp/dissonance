'use strict'

// dissonance:// links. Pure, so the strict validation is unit-testable.
const SCHEME = 'dissonance:'

// Invite codes are base64url (see Dissonance.Invites): letters, digits, "_" and "-".
const INVITE_CODE = /^[A-Za-z0-9_-]{1,64}$/

/**
 * Maps a dissonance:// link to a path inside the web app, or null when it is not
 * a link we understand. Anything else in the link (query, hash, extra segments)
 * is rejected or dropped: a link can only ever open a known page of the app.
 *   dissonance://invite/CODE -> /app/invite/CODE
 *   dissonance://open        -> /app  (just bring the app up; used after setting a password in a browser)
 * Links never carry secrets: the password link is an https:// address, not one of these.
 */
function parseDeepLink(raw) {
  if (typeof raw !== 'string' || raw.length > 256) return null
  let url
  try {
    url = new URL(raw)
  } catch {
    return null
  }
  if (url.protocol !== SCHEME || url.username || url.password || url.port) return null
  if (url.hostname === 'open' && (url.pathname === '' || url.pathname === '/') && !url.search && !url.hash) {
    return '/app'
  }
  if (url.hostname === 'invite') {
    const match = /^\/([^/]+)\/?$/.exec(url.pathname)
    if (match && INVITE_CODE.test(match[1])) return `/app/invite/${match[1]}`
  }
  return null
}

/** First command-line argument that is a valid link (Windows/Linux pass the link as an argument). */
function findDeepLink(argv) {
  for (const arg of argv || []) {
    const path = parseDeepLink(arg)
    if (path) return path
  }
  return null
}

module.exports = { SCHEME, parseDeepLink, findDeepLink }
