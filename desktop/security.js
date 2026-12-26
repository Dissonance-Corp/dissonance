'use strict'

const { app, shell } = require('electron')

function openExternally(policy, rawUrl) {
  if (policy.isSafeExternal(rawUrl)) shell.openExternal(rawUrl)
}

/**
 * Applies the same guards to every web contents the app ever creates, so a
 * window opened later can't skip them.
 *  - <webview> tags are never allowed.
 *  - Main-frame navigation and redirects stay on the app. The "Entrar com Google"
 *    link is turned into `onGoogleLogin()` (sign-in in the system browser, because
 *    Google refuses embedded ones); anything else goes to the system browser, and
 *    file:/custom schemes are dropped.
 *  - window.open never creates a window: web links open in the system browser.
 */
function installSecurityGuards(policy, { onGoogleLogin = () => {} } = {}) {
  app.on('web-contents-created', (_event, contents) => {
    contents.on('will-attach-webview', (event) => event.preventDefault())

    const guard = (event, url) => {
      if (event.isMainFrame === false) return
      if (policy.isGoogleLogin(url)) {
        event.preventDefault()
        onGoogleLogin()
      } else if (!policy.isAllowedNavigation(url)) {
        event.preventDefault()
        openExternally(policy, url)
      }
    }
    contents.on('will-navigate', guard)
    contents.on('will-redirect', guard)

    contents.setWindowOpenHandler(({ url }) => {
      openExternally(policy, url)
      return { action: 'deny' }
    })
  })
}

module.exports = { installSecurityGuards }
