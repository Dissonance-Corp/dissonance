'use strict'

// The Steam app id of a game installed through Steam, so its Steam cover can be shown.
// Steam keeps one appmanifest_<appid>.acf per installed app in the library's steamapps folder,
// with the folder the app is in under steamapps\common ("installdir"). Only the number leaves
// this machine; the paths never do.

const fsp = require('node:fs/promises')
const path = require('node:path')

/** The library's steamapps folder and the game's install folder, from its executable's path. */
function steamLibraryOf(exePath) {
  if (typeof exePath !== 'string') return null
  const match = /^(.*[\\/]steamapps)[\\/]common[\\/]([^\\/]+)[\\/]/i.exec(exePath)
  return match ? { steamapps: match[1], installdir: match[2] } : null
}

/** `{ appid, installdir }` from the text of an appmanifest_*.acf, or null. */
function parseAppManifest(text) {
  if (typeof text !== 'string') return null
  const appid = /"appid"\s+"(\d+)"/i.exec(text)
  const installdir = /"installdir"\s+"([^"]*)"/i.exec(text)
  if (!appid || !installdir) return null
  const id = Number(appid[1])
  return Number.isSafeInteger(id) && id > 0 ? { appid: id, installdir: installdir[1] } : null
}

// steamapps + installdir (lower case) -> app id or null. A game does not move while it runs.
const cache = new Map()

/** The Steam app id of the game at `exePath`, or null (not a Steam game, or not found). */
async function steamAppIdOf(exePath, fs = fsp) {
  const lib = steamLibraryOf(exePath)
  if (!lib) return null
  const key = `${lib.steamapps}|${lib.installdir}`.toLowerCase()
  if (cache.has(key)) return cache.get(key)
  let found = null
  try {
    const names = (await fs.readdir(lib.steamapps)).filter((n) => /^appmanifest_\d+\.acf$/i.test(n))
    for (const name of names) {
      let manifest = null
      try {
        manifest = parseAppManifest(await fs.readFile(path.join(lib.steamapps, name), 'utf8'))
      } catch {
        continue
      }
      if (manifest && manifest.installdir.toLowerCase() === lib.installdir.toLowerCase()) {
        found = manifest.appid
        break
      }
    }
  } catch {
    found = null
  }
  if (cache.size > 50) cache.clear()
  cache.set(key, found)
  return found
}

module.exports = { steamLibraryOf, parseAppManifest, steamAppIdOf }
