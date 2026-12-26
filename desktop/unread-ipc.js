'use strict'

const { app, BrowserWindow, ipcMain, nativeImage } = require('electron')
const { normalizeUnreadCount, unreadDescription, createDotBitmap } = require('./badge')

const OVERLAY_SIZE = 16

// The page reports how many messages are unread. macOS/Linux show a count badge;
// Windows has no numeric badge API, so it gets a red dot on the taskbar button.
function registerUnreadIpc(policy) {
  let dot = null // built once, after Electron is ready

  ipcMain.on('dissonance:set-unread', (event, value) => {
    if (!policy.isTrustedSender(event)) return
    const count = normalizeUnreadCount(value)

    if (process.platform === 'win32') {
      const win = BrowserWindow.fromWebContents(event.sender)
      if (!win || win.isDestroyed()) return
      dot ??= nativeImage.createFromBitmap(createDotBitmap(OVERLAY_SIZE), {
        width: OVERLAY_SIZE,
        height: OVERLAY_SIZE,
      })
      win.setOverlayIcon(count > 0 ? dot : null, unreadDescription(count))
    } else {
      app.setBadgeCount(count)
    }
  })
}

module.exports = { registerUnreadIpc }
