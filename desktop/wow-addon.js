'use strict'

// Installs the Dissonance addon into World of Warcraft: Forever. No Electron imports,
// so this is unit-testable. Only the game's own `Interface/AddOns/Dissonance` folder is
// ever written; other addons and the rest of the game are never touched.
const fs = require('node:fs')
const path = require('node:path')

const ADDON = 'Dissonance'
const FOREVER_DIR = '_forever_'

/**
 * The game folder (`...\_forever_`) of a running `Wow.exe`, or null when the process is
 * not WoW: Forever. Other editions use a different `## Interface` number, so the addon
 * is only offered where it is known to load.
 */
function flavorDirOf(exePath) {
  if (typeof exePath !== 'string' || exePath === '') return null
  const win = path.win32
  if (!win.isAbsolute(exePath) || win.basename(exePath).toLowerCase() !== 'wow.exe') return null
  const dir = win.dirname(exePath)
  return win.basename(dir).toLowerCase() === FOREVER_DIR ? dir : null
}

/** Drives looked at for an installed game. Fixed list: probing every letter can hang on dead network drives. */
const DRIVES = ['C', 'D', 'E', 'F', 'G', 'H']
const INSTALL_ROOTS = ['Program Files (x86)', 'Program Files', '', 'Games', 'Battle.net']

/** Places where the Battle.net launcher usually puts WoW: Forever (`...\World of Warcraft\_forever_`). */
function candidateFlavorDirs(drives = DRIVES) {
  const dirs = []
  for (const drive of drives) {
    for (const root of INSTALL_ROOTS) {
      dirs.push(path.win32.join(`${drive}:\\`, root, 'World of Warcraft', FOREVER_DIR))
    }
  }
  return dirs
}

/**
 * The WoW: Forever folders that exist on this machine, game running or not. A folder only
 * counts when `Wow.exe` is inside it, so a leftover empty folder is never touched.
 */
function findInstalledFlavorDirs(exists = fs.existsSync, candidates = candidateFlavorDirs()) {
  return candidates.filter((dir) => exists(path.win32.join(dir, 'Wow.exe')))
}

/** `## Version: 1.2.3` from a .toc file's text, or null. */
function parseTocVersion(text) {
  const match = /^\s*##\s*Version:\s*([0-9]+(?:\.[0-9]+)*)\s*$/m.exec(String(text))
  return match ? match[1] : null
}

/** <0, 0 or >0 like a comparator, for dotted numeric versions ("0.10.0" > "0.9.0"). */
function compareVersions(a, b) {
  const pa = String(a).split('.').map(Number)
  const pb = String(b).split('.').map(Number)
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const diff = (pa[i] || 0) - (pb[i] || 0)
    if (diff !== 0) return diff
  }
  return 0
}

function readVersion(dir) {
  try {
    return parseTocVersion(fs.readFileSync(path.join(dir, `${ADDON}.toc`), 'utf8'))
  } catch {
    return null
  }
}

function addonFolder(flavorDir) {
  return path.join(flavorDir, 'Interface', 'AddOns', ADDON)
}

/**
 * What an install would do: { bundled, installed, needsInstall }. `needsInstall` is false
 * when the game has no Interface folder (not a real install) or the installed copy is
 * already as new as ours (a newer one is never overwritten).
 */
function inspectAddon(sourceDir, flavorDir) {
  const bundled = readVersion(sourceDir)
  const installed = readVersion(addonFolder(flavorDir))
  const hasInterface = fs.existsSync(path.join(flavorDir, 'Interface'))
  const needsInstall = hasInterface && bundled !== null && (installed === null || compareVersions(bundled, installed) > 0)
  return { bundled, installed, needsInstall }
}

/** Copies the addon (flat folder: .toc and .lua files) into the game. Never throws. */
function installAddon(sourceDir, flavorDir) {
  try {
    const { bundled, installed, needsInstall } = inspectAddon(sourceDir, flavorDir)
    if (!needsInstall) return { status: 'unchanged', version: installed }
    const target = addonFolder(flavorDir)
    fs.mkdirSync(target, { recursive: true })
    for (const entry of fs.readdirSync(sourceDir, { withFileTypes: true })) {
      if (!entry.isFile() || !/^[\w.-]+\.(toc|lua)$/.test(entry.name)) continue
      // Read + write instead of copyFile: the source is inside app.asar in an installed build.
      fs.writeFileSync(path.join(target, entry.name), fs.readFileSync(path.join(sourceDir, entry.name)))
    }
    return { status: installed === null ? 'installed' : 'updated', version: bundled }
  } catch (error) {
    return { status: 'error', error: String(error && error.message) }
  }
}

module.exports = {
  ADDON,
  flavorDirOf,
  candidateFlavorDirs,
  findInstalledFlavorDirs,
  parseTocVersion,
  compareVersions,
  inspectAddon,
  installAddon,
  addonFolder,
}
