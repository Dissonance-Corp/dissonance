'use strict'

const { app, BrowserWindow, ipcMain, screen } = require('electron')
const path = require('node:path')
const { resolveOverlayBounds, sanitizeDrawEvent } = require('./overlay-geometry')
const { createWindowTracker } = require('./window-rect')

const OVERLAY_PAGE = path.join(__dirname, 'overlay.html')
const POLL_MS = 150

/**
 * Shows, over the screen or window this person is sharing, what the viewers draw on it
 * (Windows only). It is a transparent window that ignores the mouse and is hidden from
 * screen capture: otherwise the drawings would be captured and sent back to the viewers.
 *
 * The page asks for it with `start` once a share is running; `setSource` (called by the
 * share picker) says which screen or window was chosen.
 */
function createAnnotationOverlay(policy) {
  const tracker = createWindowTracker()
  let source = null // { id, displayId } of the share the user picked last
  let aspect = 0 // width / height of the shared video
  let size = null // its exact { width, height }, when the page said
  let active = false
  let win = null
  let timer = null
  let lastShown = null // 'x,y,w,h' of the overlay, or null while hidden
  let ticking = false

  function hide() {
    lastShown = null
    if (win && !win.isDestroyed() && win.isVisible()) win.hide()
  }

  function ensureWindow() {
    if (win && !win.isDestroyed()) return win
    win = new BrowserWindow({
      show: false,
      transparent: true,
      frame: false,
      resizable: false,
      movable: false,
      focusable: false,
      skipTaskbar: true,
      hasShadow: false,
      alwaysOnTop: true,
      webPreferences: {
        preload: path.join(__dirname, 'overlay-preload.js'),
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: true,
        webSecurity: true,
        devTools: false,
      },
    })
    win.setAlwaysOnTop(true, 'screen-saver')
    win.setIgnoreMouseEvents(true)
    win.setContentProtection(true) // keeps the drawings out of the captured video
    win.on('closed', () => {
      win = null
      lastShown = null
    })
    win.loadFile(OVERLAY_PAGE).catch((error) => {
      console.warn(`[overlay] could not load the page: ${error && error.message}`)
    })
    return win
  }

  async function place() {
    const target = await resolveOverlayBounds({
      source,
      aspect,
      size,
      displays: screen.getAllDisplays(),
      primary: screen.getPrimaryDisplay(),
      queryWindow: (hwnd) => tracker.query(hwnd),
      toDip: (rect) => screen.screenToDipRect(null, rect),
    })
    if (!active) return
    if (!target.show) return hide()
    const { x, y, width, height } = target.bounds
    const key = [x, y, width, height].join(',')
    const overlay = ensureWindow()
    if (key !== lastShown) {
      overlay.setBounds({ x, y, width, height })
      lastShown = key
    }
    if (!overlay.isVisible()) overlay.showInactive()
  }

  async function tick() {
    if (ticking) return
    ticking = true
    try {
      await place()
    } catch (error) {
      console.warn(`[overlay] could not place the overlay: ${error && error.message}`)
    } finally {
      ticking = false
    }
  }

  function stop() {
    active = false
    clearInterval(timer)
    timer = null
    tracker.stop()
    if (win && !win.isDestroyed()) win.destroy()
    win = null
    lastShown = null
  }

  function start(videoAspect, videoWidth, videoHeight) {
    if (process.platform !== 'win32' || !source) return false
    aspect = Number.isFinite(videoAspect) && videoAspect > 0 ? videoAspect : 0
    const sane = (n) => Number.isFinite(n) && n > 0 && n < 100000
    size = sane(videoWidth) && sane(videoHeight) ? { width: Math.round(videoWidth), height: Math.round(videoHeight) } : null
    if (!active) {
      active = true
      timer = setInterval(tick, POLL_MS)
    }
    tick()
    return true
  }

  ipcMain.handle('dissonance:overlay-start', (event, videoAspect, videoWidth, videoHeight) => {
    if (!policy.isTrustedSender(event)) return false
    return start(videoAspect, Number(videoWidth), Number(videoHeight))
  })
  ipcMain.on('dissonance:overlay-stop', (event) => {
    if (policy.isTrustedSender(event)) stop()
  })
  ipcMain.on('dissonance:overlay-event', (event, raw) => {
    if (!policy.isTrustedSender(event) || !active || !win || win.isDestroyed()) return
    const drawEvent = sanitizeDrawEvent(raw)
    if (drawEvent) win.webContents.send('dissonance:overlay-event', drawEvent)
  })
  app.on('before-quit', stop)

  return {
    /** `video` is the capture source the user picked (a desktopCapturer source). */
    setSource(video) {
      source = video && typeof video.id === 'string' ? { id: video.id, displayId: video.display_id || '' } : null
      if (active) tick()
    },
    stop,
  }
}

module.exports = { createAnnotationOverlay }
