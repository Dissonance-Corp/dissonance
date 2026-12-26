'use strict'

const { BrowserWindow, desktopCapturer, dialog, ipcMain, shell, systemPreferences } = require('electron')
const path = require('node:path')
const { isLocalFile } = require('./config')
const { describeSources, resolveChoice, usesSystemPortal } = require('./screen-sources')
const { sourceForWindow } = require('./game-window')

const PICKER_PAGE = path.join(__dirname, 'screen-picker.html')
const SCREEN_RECORDING_SETTINGS = 'x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture'

let pickerOpen = false

function listSources() {
  return desktopCapturer.getSources({
    types: ['screen', 'window'],
    thumbnailSize: { width: 320, height: 180 },
    fetchWindowIcons: true,
  })
}

/** macOS refuses to capture until the user allows Screen Recording; explain it instead of showing blank thumbnails. */
async function explainScreenRecording(parent) {
  const { response } = await dialog.showMessageBox(parent, {
    type: 'info',
    title: 'Permissão necessária',
    message: 'O Dissonance precisa da permissão de Gravação de Tela',
    detail:
      'Abra Ajustes do Sistema > Privacidade e Segurança > Gravação de Tela, ative o Dissonance e abra o aplicativo de novo.',
    buttons: ['Abrir ajustes', 'Cancelar'],
    defaultId: 0,
    cancelId: 1,
  })
  if (response === 0) shell.openExternal(SCREEN_RECORDING_SETTINGS)
}

/** Opens the modal picker and resolves to Electron `streams`, or null when the user cancels. */
function showPicker(parent, offered, audioRequested) {
  return new Promise((resolve) => {
    const win = new BrowserWindow({
      parent,
      modal: true,
      width: 760,
      height: 560,
      minWidth: 520,
      minHeight: 380,
      minimizable: false,
      maximizable: false,
      show: false,
      autoHideMenuBar: true,
      title: 'Transmitir',
      // No Windows title bar / accent-coloured border: the page draws its own header and X
      // (and that header drags the window).
      frame: false,
      backgroundColor: '#141518',
      icon: path.join(__dirname, 'build', 'icon.png'),
      webPreferences: {
        preload: path.join(__dirname, 'picker-preload.js'),
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: true,
        webSecurity: true,
        devTools: false,
      },
    })
    win.removeMenu()

    // Only this window's own page may talk to these channels.
    const fromPicker = (event) =>
      event.sender === win.webContents &&
      event.senderFrame &&
      !event.senderFrame.parent &&
      isLocalFile(event.senderFrame.url, PICKER_PAGE)

    let settled = false
    const finish = (streams) => {
      if (settled) return
      settled = true
      ipcMain.removeHandler('dissonance:picker-init')
      ipcMain.removeListener('dissonance:picker-choose', onChoose)
      ipcMain.removeListener('dissonance:picker-cancel', onCancel)
      if (!win.isDestroyed()) win.destroy()
      resolve(streams)
    }
    const onChoose = (event, choice) => {
      if (!fromPicker(event)) return
      const streams = resolveChoice(choice, offered, { audioRequested })
      if (streams) finish(streams)
    }
    const onCancel = (event) => {
      if (fromPicker(event)) finish(null)
    }

    ipcMain.handle('dissonance:picker-init', (event) => {
      if (!fromPicker(event)) return { sources: [], canShareAudio: false }
      return { sources: describeSources(offered), canShareAudio: process.platform === 'win32' && audioRequested }
    })
    ipcMain.on('dissonance:picker-choose', onChoose)
    ipcMain.on('dissonance:picker-cancel', onCancel)

    win.once('ready-to-show', () => win.show())
    win.on('closed', () => {
      if (!settled) console.warn('[screen-share] picker window closed before a choice')
      finish(null)
    })
    win.webContents.on('render-process-gone', (_event, details) => {
      console.warn(`[screen-share] picker renderer gone: ${details && details.reason}`)
    })
    win.webContents.on('did-fail-load', (_event, code, description) => {
      console.warn(`[screen-share] picker failed to load: ${code} ${description}`)
    })
    win.loadFile(PICKER_PAGE).catch((error) => {
      console.warn(`[screen-share] picker loadFile failed: ${error && error.message}`)
      finish(null)
    })
  })
}

/**
 * Streams for the window `hwnd` (a game the user chose to share from the suggestion),
 * or null when that window is gone. A window is shared without sound (see resolveChoice).
 */
async function pickWindowByHandle(hwnd, audioRequested) {
  const sources = await listSources()
  const source = sourceForWindow(sources, hwnd)
  if (!source) return null
  return resolveChoice({ id: source.id, audio: true }, sources, { audioRequested })
}

/**
 * Asks the user what to share. Resolves to Electron `streams` ({ video, audio? })
 * or null when cancelled or unavailable. One picker at a time.
 *  - Linux/Wayland: listing sources already shows the system portal's picker.
 *  - macOS: the system picker (macOS 15+) is enabled in session.js and never reaches here.
 */
async function pickSource({ parent, audioRequested }) {
  if (pickerOpen || !parent || parent.isDestroyed()) {
    console.warn(`[screen-share] not opened: pickerOpen=${pickerOpen} parent=${Boolean(parent)}`)
    return null
  }
  pickerOpen = true
  try {
    if (process.platform === 'darwin' && systemPreferences.getMediaAccessStatus('screen') === 'denied') {
      await explainScreenRecording(parent)
      return null
    }
    if (usesSystemPortal()) {
      const [source] = await listSources()
      return source ? { video: source } : null
    }
    const ownId = parent.getMediaSourceId()
    const offered = (await listSources()).filter((source) => source.id !== ownId)
    if (offered.length === 0 || parent.isDestroyed()) {
      console.warn(`[screen-share] nothing to offer: sources=${offered.length}`)
      return null
    }
    return await showPicker(parent, offered, audioRequested)
  } finally {
    pickerOpen = false
  }
}

module.exports = { pickSource, pickWindowByHandle }
