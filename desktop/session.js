'use strict'

const { session } = require('electron')
const { pickSource, pickWindowByHandle } = require('./screen-picker')
const { gameShare } = require('./game-share')

// `isMuted` (optional) answers "are notifications silenced from the tray?". It is
// read on every check, so toggling takes effect at once: with the permission
// denied, the page sees Notification.permission !== 'granted' and sends none.
// `getWindow` returns the main window, which the screen-share picker attaches to.
// onSource (optional) is told which screen or window the user picked, for the drawing overlay.
function configureSession(policy, isMuted = () => false, getWindow = () => null, onSource = () => {}) {
  const ses = session.defaultSession
  const allowed = (permission, ...urls) =>
    !(permission === 'notifications' && isMuted()) && policy.isPermissionGranted(permission, ...urls)

  // Requests: only the Dissonance origin, in the page and in the frame asking.
  ses.setPermissionRequestHandler((webContents, permission, callback, details) => {
    callback(allowed(permission, webContents.getURL(), details && details.requestingUrl))
  })

  // Silent checks (e.g. "may I read device labels?") follow the same rule.
  ses.setPermissionCheckHandler((webContents, permission, requestingOrigin, details) => {
    return allowed(
      permission,
      webContents ? webContents.getURL() : '',
      requestingOrigin,
      details && details.requestingUrl,
    )
  })

  // getDisplayMedia() has no built-in picker in Electron, so the user chooses a
  // screen or window in our own dialog (screen-picker.js). Answering null makes
  // the page's getDisplayMedia() reject, which the app treats as "cancelled".
  // On macOS 15+ the system picker is used instead and this handler is not called.
  ses.setDisplayMediaRequestHandler(
    async (request, callback) => {
      // The callback may be used only once, and it throws for an invalid answer.
      let answered = false
      const answer = (streams) => {
        if (answered) return
        answered = true
        try {
          callback(streams)
        } catch {
          callback(null)
        }
      }
      try {
        const frameUrl = request.frame && request.frame.url
        if (!frameUrl || !policy.isAppOrigin(frameUrl)) {
          console.warn(`[screen-share] refused: request from ${frameUrl || 'unknown frame'}`)
          return answer(null)
        }
        // "Share this game" was clicked: go straight to the game's window. If it closed
        // meanwhile, fall back to the regular picker.
        const armed = gameShare.consume()
        let streams = armed ? await pickWindowByHandle(armed.hwnd, request.audioRequested).catch(() => null) : null
        if (!streams) streams = await pickSource({ parent: getWindow(), audioRequested: request.audioRequested })
        if (!streams) console.warn('[screen-share] no source chosen (cancelled, or nothing to offer)')
        else onSource(streams.video)
        answer(streams)
      } catch (error) {
        console.warn(`[screen-share] failed: ${error && error.message}`)
        answer(null)
      }
    },
    { useSystemPicker: true },
  )
}

module.exports = { configureSession }
