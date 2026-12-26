'use strict'

/**
 * Reload shortcuts for the installed app. It has no menu (main.js removes the default one,
 * which also carried Ctrl+R), so the window handles the keys itself, like Discord:
 *   Ctrl+R / F5 (Cmd+R on macOS)             -> 'reload'
 *   Ctrl+Shift+R / Ctrl+F5 / Shift+F5        -> 'hard-reload' (ignores the cache)
 * Returns null for anything else. `input` is Electron's before-input-event Input.
 */
function reloadShortcut(input, platform = process.platform) {
  if (!input || input.type !== 'keyDown' || input.isAutoRepeat) return null
  // Ctrl+Alt is how Windows reports AltGr: it types characters, it is not a shortcut.
  if (input.alt) return null
  const key = String(input.key || '').toLowerCase()
  if (key === 'f5') return input.control || input.shift ? 'hard-reload' : 'reload'
  const modifier = platform === 'darwin' ? input.meta : input.control
  if (key === 'r' && modifier) return input.shift ? 'hard-reload' : 'reload'
  return null
}

module.exports = { reloadShortcut }
