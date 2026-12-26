'use strict'

const { BrowserWindow, ipcMain } = require('electron')
const { isLocalFile } = require('./config')

// On Windows the native title bar cannot be coloured nor given macOS-style buttons, so the
// window has no frame and the page draws its own bar (frontend DesktopTitleBar, and the
// offline page). macOS and Linux keep their native one.
function usesCustomTitleBar(platform = process.platform) {
  return platform === 'win32'
}

const ACTIONS = new Set(['minimize', 'toggle-maximize', 'close'])

/** What the bar needs to draw itself. */
function windowState(win) {
  return {
    customTitleBar: usesCustomTitleBar(),
    maximized: win.isMaximized(),
    fullscreen: win.isFullScreen(),
    focused: win.isFocused(),
  }
}

/** Runs one of the bar's buttons. Anything not in the list is ignored. */
function runWindowAction(win, action) {
  if (!ACTIONS.has(action)) return false
  if (action === 'minimize') win.minimize()
  else if (action === 'close') win.close() // the window's own close handler decides: tray or quit
  else if (win.isMaximized()) win.unmaximize()
  else win.maximize()
  return true
}

/** Tells the page when the bar must redraw (maximised, fullscreen, focus). */
function watchWindowState(win) {
  const send = () => {
    if (win.isDestroyed() || win.webContents.isDestroyed()) return
    win.webContents.send('dissonance:window-state', windowState(win))
  }
  for (const event of ['maximize', 'unmaximize', 'enter-full-screen', 'leave-full-screen', 'focus', 'blur']) {
    win.on(event, send)
  }
}

/**
 * IPC for the bar. Only the Dissonance page and the bundled offline page, in their top
 * frame, may use it, and only for the window they are in.
 */
function registerWindowControls(policy, offlinePage) {
  const allowed = (event) => {
    if (policy.isTrustedSender(event)) return true
    const frame = event && event.senderFrame
    return Boolean(frame && !frame.parent && isLocalFile(frame.url, offlinePage))
  }
  const windowOf = (event) => {
    const win = BrowserWindow.fromWebContents(event.sender)
    return win && !win.isDestroyed() ? win : null
  }

  ipcMain.handle('dissonance:window-state', (event) => {
    const win = allowed(event) && windowOf(event)
    return win ? windowState(win) : null
  })
  ipcMain.on('dissonance:window-action', (event, action) => {
    const win = allowed(event) && windowOf(event)
    if (win) runWindowAction(win, action)
  })
}

module.exports = { usesCustomTitleBar, windowState, runWindowAction, watchWindowState, registerWindowControls }
