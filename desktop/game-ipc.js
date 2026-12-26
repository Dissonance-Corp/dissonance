'use strict'

const { execFile } = require('node:child_process')
const { app, ipcMain } = require('electron')
const { parsePs, parseTasklistCsv } = require('./games')
const { currentGame, findGameWindow, listWindows } = require('./game-window')
const { gameShare } = require('./game-share')
const { steamAppIdOf } = require('./steam-app')

/** Lists running process names. Never leaves this process: only a matched game name is returned. */
function listProcessNames() {
  return new Promise((resolve) => {
    const [cmd, args, parse] =
      process.platform === 'win32'
        ? ['tasklist', ['/FO', 'CSV', '/NH'], parseTasklistCsv]
        : ['ps', ['-axo', 'comm='], parsePs]
    execFile(cmd, args, { timeout: 5000, maxBuffer: 8 * 1024 * 1024, windowsHide: true }, (err, stdout) => {
      resolve(err ? [] : parse(stdout))
    })
  })
}

// The executable's icon, as a data: URL. One per path: the icon of a game does not change while it runs.
const iconCache = new Map()
async function iconOf(exePath) {
  if (!exePath) return ''
  if (iconCache.has(exePath)) return iconCache.get(exePath)
  let url = ''
  try {
    const image = await app.getFileIcon(exePath, { size: 'large' })
    if (!image.isEmpty()) url = image.toDataURL()
  } catch {
    // protected or missing executable: the page shows a generic icon
  }
  if (iconCache.size > 50) iconCache.clear()
  iconCache.set(exePath, url)
  return url
}

// The page asks for the current game only when the user turned on game activity.
// Only the top frame of the Dissonance origin is answered.
function registerGameIpc(
  policy,
  { readWowCharacter = () => null, wowAddonStatus = async () => ({ outdated: false }), updateWowAddon = async () => ({ status: 'unchanged' }) } = {},
) {
  ipcMain.handle('dissonance:current-game', async (event) => {
    if (!policy.isTrustedSender(event)) return null
    // The game with a window first: a game left running in the background must not win.
    const [windows, processes] = await Promise.all([listWindows(), listProcessNames()])
    return currentGame(windows, processes)
  })

  // The game being played, with its window, for the "share this game" suggestion. Windows only.
  // It stays on this machine; the page gets the game's name and icon, never the window handle.
  ipcMain.handle('dissonance:game-share-info', async (event) => {
    if (!policy.isTrustedSender(event)) return null
    const match = findGameWindow(await listWindows())
    gameShare.remember(match)
    if (!match) return null
    // The icon of its executable and, for a Steam game, its app id (for the Steam cover).
    const [icon, steamAppId] = await Promise.all([iconOf(match.path), steamAppIdOf(match.path)])
    return { game: match.game, icon, steamAppId }
  })

  // The WoW character the Dissonance addon saved on disk (null unless the user turned the addon on).
  ipcMain.handle('dissonance:wow-character', (event) => {
    if (!policy.isTrustedSender(event)) return null
    try {
      return readWowCharacter()
    } catch {
      return null
    }
  })

  // Is the addon in the game older than the one this app ships? { outdated } only: no paths leave here.
  ipcMain.handle('dissonance:wow-addon-status', async (event) => {
    if (!policy.isTrustedSender(event)) return { outdated: false }
    try {
      const { outdated, installed, bundled } = await wowAddonStatus()
      return { outdated: outdated === true, installed: installed || null, bundled: bundled || null }
    } catch {
      return { outdated: false }
    }
  })

  // The "Atualizar addon" button: installs the newer addon into the game now. Resolves to true when updated.
  ipcMain.handle('dissonance:wow-addon-update', async (event) => {
    if (!policy.isTrustedSender(event)) return false
    try {
      return (await updateWowAddon()).status === 'updated'
    } catch {
      return false
    }
  })

  // "Share this game": the next screen-share request goes straight to that window, without the picker.
  ipcMain.handle('dissonance:game-share-arm', (event) => {
    if (!policy.isTrustedSender(event)) return false
    return gameShare.arm()
  })
}

module.exports = { registerGameIpc }
