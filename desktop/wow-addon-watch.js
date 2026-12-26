'use strict'

// Keeps the WoW addon installed, with no questions. Looks for WoW: Forever on disk (the game
// does not have to be running) and, when it is not found there, for a running Wow.exe. Installs
// when the addon is missing and updates it when ours is newer. Everything it touches is
// injected, so tests run without Electron or a game.
const { flavorDirOf, inspectAddon, installAddon } = require('./wow-addon')

const CHECK_EVERY_MS = 60_000

/**
 * deps: settings ({get}), findInstalled() -> folders, listWindows(), findGameWindow(entries),
 *       sourceDir, log(msg), onInstalled(result), setTimer/clearTimer (tests).
 * Setting used: wowAddonEnabled (on by default; the tray item turns it off).
 */
function createWowAddonWatcher(deps) {
  const {
    settings,
    findInstalled,
    listWindows,
    findGameWindow,
    sourceDir,
    log = () => {},
    onInstalled = () => {},
    setTimer = setInterval,
    clearTimer = clearInterval,
  } = deps

  let timer = null
  let busy = false
  let flavorDir = null // the game folder in use, for reading the character file
  const done = new Set() // folders where the addon is current: not looked at again until recheck()

  function ensureInstalled(dir) {
    if (done.has(dir)) return
    const plan = inspectAddon(sourceDir, dir)
    if (plan.needsInstall) {
      const result = installAddon(sourceDir, dir)
      if (result.status === 'error') {
        log(`could not install the WoW addon: ${result.error}`)
        return // tried again on the next check
      }
      onInstalled(result)
    } else if (plan.installed === null) {
      return // nothing to install into yet (no Interface folder): look again later
    }
    done.add(dir) // installed and current, also when the user put it there by hand
  }

  /** The game folders on this machine: on disk first, else the one of a running Wow.exe. */
  async function locate() {
    let dirs = findInstalled()
    if (dirs.length === 0) {
      // Not in a usual place: a running game still tells where it lives.
      const match = findGameWindow(await listWindows())
      const dir = match && flavorDirOf(match.path)
      if (dir) dirs = [dir]
    }
    return dirs
  }

  async function tick() {
    if (busy || !settings.get('wowAddonEnabled')) return
    busy = true
    try {
      const dirs = await locate()
      if (dirs.length === 0) return
      flavorDir = dirs[0]
      for (const dir of dirs) ensureInstalled(dir)
    } catch (error) {
      log(`WoW addon check failed: ${error && error.message}`)
    } finally {
      busy = false
    }
  }

  /**
   * Is the addon in the game older than ours? { outdated, installed, bundled }. Answers even
   * with the addon option off (the tick does not run then), so the page can offer the update.
   */
  async function status() {
    try {
      for (const dir of await locate()) {
        const plan = inspectAddon(sourceDir, dir)
        if (plan.needsInstall && plan.installed !== null) {
          return { outdated: true, installed: plan.installed, bundled: plan.bundled }
        }
      }
    } catch (error) {
      log(`WoW addon status failed: ${error && error.message}`)
    }
    return { outdated: false, installed: null, bundled: null }
  }

  /**
   * The user asked to update: installs the newer addon now, whatever the option says.
   * Only touches copies that are older (a missing or newer one is left alone).
   * Resolves to { status: 'updated' | 'unchanged' | 'error', version?, error? }.
   */
  async function update() {
    try {
      let result = { status: 'unchanged', version: null }
      for (const dir of await locate()) {
        const plan = inspectAddon(sourceDir, dir)
        if (!plan.needsInstall || plan.installed === null) continue
        const installed = installAddon(sourceDir, dir)
        if (installed.status === 'error') {
          log(`could not update the WoW addon: ${installed.error}`)
          return installed
        }
        onInstalled(installed)
        done.add(dir)
        result = installed
      }
      return result
    } catch (error) {
      return { status: 'error', error: String(error && error.message) }
    }
  }

  return {
    tick,
    status,
    update,
    start() {
      if (timer) return
      timer = setTimer(tick, CHECK_EVERY_MS)
      if (timer && timer.unref) timer.unref()
      void tick()
    },
    stop() {
      if (timer) clearTimer(timer)
      timer = null
    },
    /** The user changed the choice (tray): look again. */
    recheck() {
      done.clear()
      void tick()
    },
    /** The game folder found last, for reading the character file. */
    getFlavorDir: () => flavorDir,
  }
}

module.exports = { CHECK_EVERY_MS, createWowAddonWatcher }
