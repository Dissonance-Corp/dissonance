'use strict'

// The update check that runs while the startup window is on screen (Windows).
// No Electron imports: it drives the updater of updater.js, so it is testable with a fake.

const CHECK_TIMEOUT_MS = 6000 // a slow or unreachable server must not hold the app back
const MIN_SHOWN_MS = 900 // long enough to read, short enough not to annoy

/**
 * Checks for an update and, when there is one, waits for its download.
 * Resolves to 'install' (the update is downloaded: quit and install it) or 'open' (no update,
 * an error, or no answer within the timeout: open the app; the background updater keeps going).
 * `show(state)` gets { phase: 'checking' | 'downloading' | 'installing' | 'starting', percent, version }.
 */
function runStartupUpdate({
  updater,
  show,
  timeoutMs = CHECK_TIMEOUT_MS,
  minShownMs = MIN_SHOWN_MS,
  now = Date.now,
  setTimer = setTimeout,
  clearTimer = clearTimeout,
}) {
  const started = now()
  return new Promise((resolve) => {
    let finished = false
    let stop = () => {}
    let timeout = null

    function finish(outcome, state) {
      if (finished) return
      finished = true
      stop()
      if (timeout) clearTimer(timeout)
      show(state)
      const wait = Math.max(0, minShownMs - (now() - started))
      setTimer(() => resolve(outcome), wait)
    }

    function follow({ status, version, percent }) {
      if (status === 'downloading') {
        // Once a download has started the window waits for it, like the native app.
        if (timeout) clearTimer(timeout)
        timeout = null
        show({ phase: 'downloading', percent, version })
      } else if (status === 'ready') {
        finish('install', { phase: 'installing', percent: 100, version })
      } else if (status === 'idle') {
        finish('open', { phase: 'starting', percent: 100 })
      }
    }

    show({ phase: 'checking', percent: 0 })
    stop = updater.onChange(follow)
    timeout = setTimer(() => {
      timeout = null
      if (updater.getState().status === 'checking') finish('open', { phase: 'starting', percent: 100 })
    }, timeoutMs)
    Promise.resolve(updater.check()).then(() => {
      // check() does nothing when the updater is busy or disabled: follow its current state.
      if (!finished) follow(updater.getState())
    })
  })
}

module.exports = { CHECK_TIMEOUT_MS, MIN_SHOWN_MS, runStartupUpdate }
