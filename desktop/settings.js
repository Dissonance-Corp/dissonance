'use strict'

// User preferences kept in a small JSON file. No Electron imports: the caller
// passes the file path, so this is unit-testable.
const fs = require('node:fs')
const path = require('node:path')

/**
 * closeToTray: closing the window hides it in the tray instead of quitting.
 * Linux defaults to off because several desktops (e.g. stock GNOME) have no tray,
 * and a hidden window there could never be reopened.
 */
function defaultSettings(platform = process.platform) {
  // wowAddonEnabled: keep the Dissonance addon installed in World of Warcraft: Forever
  // (wow-addon-watch.js). On by default: it installs itself, the tray item turns it off.
  return {
    closeToTray: platform !== 'linux',
    startWithSystem: false,
    muteNotifications: false,
    wowAddonEnabled: true,
  }
}

/** Reads the saved preferences; unknown keys and non-boolean values fall back to the defaults. */
function loadSettings(file, platform = process.platform) {
  const defaults = defaultSettings(platform)
  try {
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'))
    const settings = {}
    for (const key of Object.keys(defaults)) {
      settings[key] = typeof raw[key] === 'boolean' ? raw[key] : defaults[key]
    }
    return settings
  } catch {
    return defaults
  }
}

/** Atomic write (temp file + rename) so a crash never leaves a half-written file. */
function writeSettings(file, settings) {
  try {
    fs.mkdirSync(path.dirname(file), { recursive: true })
    const tmp = `${file}.tmp`
    fs.writeFileSync(tmp, JSON.stringify(settings))
    fs.renameSync(tmp, file)
    return true
  } catch {
    return false
  }
}

function createSettings(file, platform = process.platform) {
  let current = loadSettings(file, platform)
  return {
    get: (key) => current[key],
    all: () => ({ ...current }),
    /** Returns false for an unknown key or a non-boolean value. */
    set(key, value) {
      if (!Object.hasOwn(current, key) || typeof value !== 'boolean') return false
      current = { ...current, [key]: value }
      writeSettings(file, current)
      return true
    },
  }
}

module.exports = { defaultSettings, loadSettings, createSettings }
