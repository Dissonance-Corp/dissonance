'use strict'

// Pure URL/IPC trust policy for the desktop shell. No Electron imports, so it is unit-testable.
const path = require('node:path')
const { fileURLToPath } = require('node:url')

const DEFAULT_APP_URL = 'https://www.dissonance.com.br'

// The web app lives under /app/; the domain root is intentionally a 404.
const APP_PATH = '/app/'

// The page's "Entrar com Google" link. The window never goes there: the shell
// signs in through the system browser instead (login.js).
const GOOGLE_LOGIN_PATH = '/auth/google'

// Permissions the Dissonance origin may use: mic/camera, screen capture, notifications,
// fullscreen, and copying text (invite links, codes) to the clipboard.
const ALLOWED_PERMISSIONS = new Set([
  'media',
  'display-capture',
  'notifications',
  'fullscreen',
  'clipboard-sanitized-write',
])

/** True when `candidate` is a file: URL pointing exactly at `filePath` (our bundled local page). */
function isLocalFile(candidate, filePath) {
  try {
    const url = new URL(candidate)
    if (url.protocol !== 'file:') return false
    const a = path.resolve(fileURLToPath(url))
    const b = path.resolve(filePath)
    return process.platform === 'linux' ? a === b : a.toLowerCase() === b.toLowerCase()
  } catch {
    return false
  }
}

function createUrlPolicy(rawAppUrl) {
  const appUrl = rawAppUrl || DEFAULT_APP_URL
  const appOrigin = new URL(appUrl).origin
  const startUrl = new URL(APP_PATH, appUrl).toString()

  /** True when the window may stay on this URL: only the app itself. */
  function isAllowedNavigation(candidate) {
    try {
      return new URL(candidate).origin === appOrigin
    } catch {
      return false
    }
  }

  /** True for the app's own Google sign-in link (not its /callback or anything under it). */
  function isGoogleLogin(candidate) {
    try {
      const url = new URL(candidate)
      return url.origin === appOrigin && url.pathname.replace(/\/$/, '') === GOOGLE_LOGIN_PATH
    } catch {
      return false
    }
  }

  /** True when the URL belongs to the Dissonance origin (used for IPC and permission checks). */
  function isAppOrigin(candidate) {
    try {
      return new URL(candidate).origin === appOrigin
    } catch {
      return false
    }
  }

  /** Only plain web links may be handed to the system browser. */
  function isSafeExternal(candidate) {
    try {
      const { protocol } = new URL(candidate)
      return protocol === 'https:' || protocol === 'http:'
    } catch {
      return false
    }
  }

  /**
   * The one check every IPC handler uses: the message must come from the top
   * frame of a page on the Dissonance origin (not a sub-frame, not another site).
   */
  function isTrustedSender(event) {
    const frame = event && event.senderFrame
    if (!frame || frame.parent) return false
    return isAppOrigin(frame.url)
  }

  /**
   * A permission is granted only to the Dissonance origin. Every URL/origin the
   * caller can name (the page, the requesting frame, the embedder) must match;
   * with no URL at all the answer is no.
   */
  function isPermissionGranted(permission, ...urls) {
    const known = urls.filter(Boolean)
    return known.length > 0 && ALLOWED_PERMISSIONS.has(permission) && known.every(isAppOrigin)
  }

  return {
    appUrl,
    appOrigin,
    startUrl,
    isAllowedNavigation,
    isGoogleLogin,
    isAppOrigin,
    isSafeExternal,
    isTrustedSender,
    isPermissionGranted,
  }
}

module.exports = { DEFAULT_APP_URL, APP_PATH, ALLOWED_PERMISSIONS, createUrlPolicy, isLocalFile }
