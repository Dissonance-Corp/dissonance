'use strict'

// Finds the window of a known game (Windows). Pure helpers plus the process listing;
// nothing here imports Electron, so tests run under plain `node --test`.
const { execFile } = require('node:child_process')
const { findGame } = require('./games')

const MAX_ENTRIES = 500
const MAX_TITLE = 200

// Processes that own a visible window: id, name, exe path, window handle and title.
// A game behind an anti-cheat (AION 2) hides the path of the process that has the window,
// but another process of the same executable shows it: the path is taken from that one, so
// the game's icon and Steam id can still be found.
const LIST_SCRIPT = [
  "$ErrorActionPreference = 'SilentlyContinue'",
  '[Console]::OutputEncoding = [System.Text.Encoding]::UTF8',
  '$all = @(Get-Process)',
  '$items = @($all | Where-Object { $_.MainWindowHandle -ne 0 } | ForEach-Object { $path = $_.Path; if (-not $path) { $name = $_.ProcessName; $path = ($all | Where-Object { $_.ProcessName -eq $name -and $_.Path } | Select-Object -First 1).Path }; [pscustomobject]@{ pid = $_.Id; name = $_.ProcessName; path = $path; hwnd = [int64]$_.MainWindowHandle; title = $_.MainWindowTitle } })',
  'ConvertTo-Json -InputObject $items -Compress',
].join('; ')

/** PowerShell's JSON (an array, or a single object when there is one process) -> clean entries. */
function parseWindowList(output) {
  let data
  try {
    data = JSON.parse(String(output).trim())
  } catch {
    return []
  }
  const list = Array.isArray(data) ? data : data && typeof data === 'object' ? [data] : []
  const entries = []
  for (const item of list.slice(0, MAX_ENTRIES)) {
    if (!item || typeof item.name !== 'string' || !item.name) continue
    const hwnd = Number(item.hwnd)
    if (!Number.isSafeInteger(hwnd) || hwnd <= 0) continue
    entries.push({
      pid: Number.isSafeInteger(item.pid) ? item.pid : 0,
      name: item.name,
      path: typeof item.path === 'string' ? item.path : '',
      hwnd,
      title: typeof item.title === 'string' ? item.title.slice(0, MAX_TITLE) : '',
    })
  }
  return entries
}

// Steam installs every app under steamapps\common\<folder>, games and tools alike. These
// folders are tools, runtimes or desktop toys, not games (lowercase).
const STEAM_NOT_GAMES = new Set([
  'steamworks shared',
  'steam controller configs',
  'steamvr',
  'steamlinuxruntime',
  'steamlinuxruntime_sniper',
  'steamlinuxruntime_soldier',
  'wallpaper_engine',
  'wallpaper engine',
  'aseprite',
  'soundpad',
  'lossless scaling',
  'obs studio',
  'blender',
  'krita',
  'bongo cat',
  'fpsvr',
  'ovr advanced settings',
  'spacewar',
])
const MAX_GAME_NAME = 80

/**
 * A Steam game's name from its executable path (the folder under steamapps\common), or null
 * for anything outside Steam's library or a known non-game. Lets every Steam game show up
 * without listing them one by one.
 */
function steamGameOf(exePath) {
  if (typeof exePath !== 'string' || exePath === '') return null
  const match = /[\\/]steamapps[\\/]common[\\/]([^\\/]+)[\\/]/i.exec(exePath)
  if (!match) return null
  const folder = match[1].trim()
  if (!folder || STEAM_NOT_GAMES.has(folder.toLowerCase())) return null
  return folder.slice(0, MAX_GAME_NAME)
}

/**
 * The window of the game being played: { game, hwnd, path, title, pid }, or null. A game from
 * the known list wins; otherwise any window of an app in Steam's library (see steamGameOf).
 */
function findGameWindow(entries) {
  const found = (entry, game) => ({ game, hwnd: entry.hwnd, path: entry.path, title: entry.title, pid: entry.pid })
  for (const entry of entries) {
    const game = findGame([entry.name])
    if (game) return found(entry, game)
  }
  for (const entry of entries) {
    const game = steamGameOf(entry.path)
    if (game) return found(entry, game)
  }
  return null
}

/**
 * The game being played: one that has a window wins over one that only has a process
 * (a launcher or a game left running in the background, e.g. Roblox, must not hide the game
 * on screen). Falls back to the process list when no known game has a window (and off Windows).
 */
function currentGame(windowEntries, processNames) {
  const windowed = findGameWindow(windowEntries)
  return windowed ? windowed.game : findGame(processNames)
}

/** The capturer source that is this window (Windows ids look like "window:<HWND>:0"), or undefined. */
function sourceForWindow(sources, hwnd) {
  if (!Number.isSafeInteger(hwnd) || hwnd <= 0) return undefined
  const prefix = `window:${hwnd}:`
  return sources.find((s) => typeof s.id === 'string' && s.id.startsWith(prefix))
}

/** Lists the processes that have a window. Resolves to [] when PowerShell is unavailable or fails. */
function listWindows() {
  if (process.platform !== 'win32') return Promise.resolve([])
  return new Promise((resolve) => {
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-Command', LIST_SCRIPT],
      { timeout: 8000, maxBuffer: 4 * 1024 * 1024, windowsHide: true },
      (err, stdout) => resolve(err ? [] : parseWindowList(stdout)),
    )
  })
}

module.exports = { parseWindowList, findGameWindow, steamGameOf, currentGame, sourceForWindow, listWindows }
