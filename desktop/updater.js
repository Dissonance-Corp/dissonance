'use strict'

// Auto-update state machine around electron-updater's `autoUpdater`. No Electron
// imports: the caller injects the autoUpdater, so it is unit-testable with a fake.

const CHECK_INTERVAL_MS = 4 * 60 * 60 * 1000 // look for updates every 4 hours
const FIRST_CHECK_DELAY_MS = 15 * 1000 // let the app settle before the first check

/**
 * status: 'idle' | 'checking' | 'downloading' | 'ready'.
 * A failed check goes back to 'idle' (the next check simply tries again): an update
 * problem must never nag the user.
 *
 * @param {object} options
 * @param {import('node:events').EventEmitter & {checkForUpdates(): Promise<unknown>, quitAndInstall(): void}} options.autoUpdater
 * @param {boolean} options.enabled   false in dev runs and where updates are unsupported
 * @param {string} [options.feedUrl]  where latest*.yml and the installer live (the Dissonance server)
 * @param {(message: string) => void} [options.log]
 */
function createUpdater({ autoUpdater, enabled, feedUrl, log = () => {}, setTimer = setTimeout, setRepeat = setInterval }) {
  let state = { status: 'idle', version: null, percent: 0 }
  const listeners = new Set()

  function update(next) {
    state = { ...state, ...next }
    for (const listener of listeners) listener({ ...state })
  }

  if (enabled) {
    // Download in the background; the install happens when the user restarts or quits.
    autoUpdater.autoDownload = true
    autoUpdater.autoInstallOnAppQuit = true
    autoUpdater.allowPrerelease = false

    // Updates come from the Dissonance server, never from GitHub (the repository
    // is private: an installed app can't read its releases). This overrides the
    // feed embedded at build time, so DISSONANCE_URL moves the updates with the app.
    if (feedUrl) {
      autoUpdater.setFeedURL({ provider: 'generic', url: feedUrl })
      // The server publishes the installer and latest.yml only (no .blockmap).
      autoUpdater.disableDifferentialDownload = true
    }

    autoUpdater.on('checking-for-update', () => update({ status: 'checking' }))
    autoUpdater.on('update-available', (info) => update({ status: 'downloading', version: info.version, percent: 0 }))
    autoUpdater.on('update-not-available', () => update({ status: 'idle' }))
    autoUpdater.on('download-progress', (progress) =>
      update({ status: 'downloading', percent: Math.max(0, Math.min(100, Math.round(progress.percent || 0))) }),
    )
    autoUpdater.on('update-downloaded', (info) => update({ status: 'ready', version: info.version, percent: 100 }))
    autoUpdater.on('error', (error) => {
      log(`update error: ${error && error.message}`)
      if (state.status !== 'ready') update({ status: 'idle' })
    })
  }

  /** Looks for an update unless one is already being checked, downloaded or waiting to install. */
  function check() {
    if (!enabled || state.status !== 'idle') return Promise.resolve()
    // Set before the async call so a second click right away cannot start a second check.
    update({ status: 'checking' })
    return Promise.resolve()
      .then(() => autoUpdater.checkForUpdates())
      .catch((error) => {
        log(`update check failed: ${error && error.message}`)
        if (state.status === 'checking') update({ status: 'idle' })
      })
  }

  /**
   * Quits and runs the installer, silently, then opens the new version. Only meaningful in the
   * 'ready' state. Silent because the installer has pages now (the "start with Windows" option):
   * an update keeps the choice made at the first install.
   */
  function install() {
    if (enabled && state.status === 'ready') autoUpdater.quitAndInstall(true, true)
  }

  /** First check shortly after launch, then periodically. Timers never keep the app alive. */
  function start() {
    if (!enabled) return
    const first = setTimer(() => check(), FIRST_CHECK_DELAY_MS)
    const repeat = setRepeat(() => check(), CHECK_INTERVAL_MS)
    if (first && first.unref) first.unref()
    if (repeat && repeat.unref) repeat.unref()
  }

  return {
    enabled,
    start,
    check,
    install,
    getState: () => ({ ...state }),
    onChange(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}

/** The electron-updater feed of the server the app talks to. */
function feedUrlFor(appOrigin) {
  return `${String(appOrigin).replace(/\/+$/, '')}/api/desktop/feed/electron`
}

/** Updates need an installed build; on Linux only the AppImage can replace itself (.deb cannot). */
function updatesSupported({ isPackaged, platform, env }) {
  if (!isPackaged) return false
  if (platform === 'linux') return Boolean(env.APPIMAGE)
  return true
}

module.exports = { CHECK_INTERVAL_MS, FIRST_CHECK_DELAY_MS, createUpdater, feedUrlFor, updatesSupported }
