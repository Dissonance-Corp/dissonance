'use strict'

const { app, BrowserWindow, dialog, ipcMain, Menu, screen } = require('electron')
const { autoUpdater } = require('electron-updater')
const path = require('node:path')
const { createUrlPolicy, isLocalFile } = require('./config')
const { configureSession } = require('./session')
const { createGoogleLogin } = require('./login')
const { installSecurityGuards } = require('./security')
const { registerGameIpc } = require('./game-ipc')
const { registerUnreadIpc } = require('./unread-ipc')
const { createAnnotationOverlay } = require('./annotation-overlay')
const { createWowAddonWatcher } = require('./wow-addon-watch')
const { findInstalledFlavorDirs } = require('./wow-addon')
const { createCharacterReader } = require('./wow-character')
const { findGameWindow, listWindows } = require('./game-window')
const { usesCustomTitleBar, registerWindowControls, watchWindowState } = require('./window-controls')
const { reloadShortcut } = require('./reload-shortcut')
const { createSettings } = require('./settings')
const { createTray } = require('./tray')
const { createUpdater, feedUrlFor, updatesSupported } = require('./updater')
const { runStartupUpdate } = require('./startup-update')
const { loadSplashStrings, format } = require('./splash-strings')
const { SCHEME, parseDeepLink, findDeepLink } = require('./deep-link')
const {
  MIN_WIDTH,
  MIN_HEIGHT,
  loadWindowState,
  saveWindowState,
  resolveBounds,
} = require('./window-state')

// Where the hosted Dissonance lives. Override with DISSONANCE_URL for testing.
const policy = createUrlPolicy(process.env.DISSONANCE_URL)

// DevTools and reload shortcuts exist only for debugging: DISSONANCE_DEBUG=1.
const DEBUG = process.env.DISSONANCE_DEBUG === '1'

const OFFLINE_PAGE = path.join(__dirname, 'offline.html')
// Also the name of the "start with the system" entry: build/installer.nsh writes the same one.
const APP_ID = 'br.net.arida.dissonance'
const SPLASH_PAGE = path.join(__dirname, 'splash.html')
// The splash texts come from the web app's catalog: next to the app once installed
// (extraResources in package.json), straight from the repository in dev runs.
const SPLASH_CATALOG = app.isPackaged
  ? path.join(process.resourcesPath, 'i18n', 'dialogs.json')
  : path.join(__dirname, '..', 'frontend', 'src', 'i18n', 'catalog', 'dialogs.json')
const ERR_ABORTED = -3 // navigation replaced or cancelled: not a real failure

const googleLogin = createGoogleLogin(policy) // a new sign-in cancels the previous one

// Registered before any window exists so every web contents gets the guards.
installSecurityGuards(policy, { onGoogleLogin: () => runGoogleLogin() })

let settings = null // created once the app is ready (needs userData)
let tray = null
let wowAddon = null // looks for WoW: Forever and offers the addon (Windows)
let isQuitting = false // true once the app is really exiting: the window may then close
let pendingPath = null // dissonance:// link received before a window existed
let splash = null // the startup update window, while it is on screen

function mainWindow() {
  return BrowserWindow.getAllWindows().find((win) => !win.isDestroyed() && win !== splash) || null
}

function showWindow(win) {
  if (win.isMinimized()) win.restore()
  win.show()
  win.focus()
}

/** Opens a page of the web app (from a dissonance:// link) in the existing window. */
function openAppPath(appPath) {
  const win = mainWindow()
  if (!win) {
    pendingPath = appPath
    return
  }
  showWindow(win)
  win.loadURL(new URL(appPath, policy.appOrigin).toString()).catch(() => {})
}

const LOGIN_FAILURES = {
  timeout: 'O login demorou demais e foi cancelado. Tente de novo.',
  denied: 'O login com Google foi recusado.',
  redeem: 'O servidor não aceitou o login. Tente de novo.',
  listen: 'Não foi possível iniciar o login neste computador.',
  open: 'Não foi possível abrir o navegador para o login.',
}

/** Google sign-in in the system browser; reloads the app once the session cookie is set. */
async function runGoogleLogin() {
  const result = await googleLogin()
  const win = mainWindow()
  if (result.ok) {
    if (!win) return
    showWindow(win)
    await win.loadURL(policy.startUrl).catch(() => {})
    return
  }
  if (result.reason === 'cancelled') return
  if (win) showWindow(win)
  await dialog.showMessageBox(win || undefined, {
    type: 'error',
    title: 'Dissonance',
    message: LOGIN_FAILURES[result.reason] || 'Não foi possível entrar com o Google.',
  })
}

function canStartWithSystem() {
  return app.isPackaged && (process.platform === 'win32' || process.platform === 'darwin')
}

/**
 * Launch at login: Windows and macOS only. Skipped in dev runs so electron.exe is never registered.
 * The window opens on screen, like a launch by hand. On Windows the entry is the Run value named
 * after the AppUserModelId, the same one the installer's "start with Windows" box writes.
 */
function setStartWithSystem(enabled) {
  if (!canStartWithSystem()) return
  app.setLoginItemSettings({ openAtLogin: enabled, args: [], name: APP_ID })
}

/**
 * The installer may have turned launching at login on (or the user off, in the system settings):
 * the tray follows what the system will really do. An entry from an older version (which started
 * hidden in the tray) is rewritten to open the window.
 */
function syncStartWithSystem() {
  if (!canStartWithSystem()) return
  const login = app.getLoginItemSettings()
  const on = process.platform === 'win32' ? login.executableWillLaunchAtLogin : login.openAtLogin
  settings.set('startWithSystem', Boolean(on))
  if (on) setStartWithSystem(true)
}

/**
 * Windows: before the app opens, a small window looks for an update and, when there is one,
 * downloads and installs it (the installer reopens the new version). Resolves to true when the
 * app is quitting to install. DISSONANCE_SPLASH_DEMO=1 shows it anywhere with a pretend update
 * (DISSONANCE_SCREENSHOT=file.png saves a picture of it).
 */
async function startupUpdate(updater) {
  const demo = process.env.DISSONANCE_SPLASH_DEMO === '1'
  const wanted = process.platform === 'win32' && updater.enabled && !process.argv.includes('--updated')
  if (!demo && !wanted) return false

  const strings = loadSplashStrings(SPLASH_CATALOG, app.getLocale())
  splash = new BrowserWindow({
    width: 300,
    height: 340,
    frame: false,
    resizable: false,
    maximizable: false,
    fullscreenable: false,
    center: true,
    show: false,
    title: 'Dissonance',
    backgroundColor: '#17171d',
    icon: path.join(__dirname, 'build', 'icon.png'),
    webPreferences: { contextIsolation: true, nodeIntegration: false, sandbox: true, devTools: DEBUG },
  })
  const win = splash
  await win.loadFile(SPLASH_PAGE).catch(() => {})
  if (!win.isDestroyed()) win.show()

  const render = ({ phase, percent, version }) => {
    if (win.isDestroyed()) return
    const text = strings ? format(strings[phase], { percent, version }) : ''
    const state = { text, percent: phase === 'downloading' ? percent : null, version: app.getVersion() }
    win.webContents.executeJavaScript(`setState(${JSON.stringify(state)})`).catch(() => {})
    // The demo's picture: the download at 42%, once the bar has caught up.
    if (demo && process.env.DISSONANCE_SCREENSHOT && percent === 42) {
      setTimeout(async () => {
        if (win.isDestroyed()) return
        const image = await win.webContents.capturePage()
        require('node:fs').writeFileSync(process.env.DISSONANCE_SCREENSHOT, image.toPNG())
      }, 400)
    }
  }
  const outcome = await runStartupUpdate({ updater: demo ? demoUpdater() : updater, show: render })

  if (outcome === 'install' && !demo) {
    // A moment on "installing" so it can be read, then the installer takes over.
    await new Promise((resolve) => setTimeout(resolve, 700))
    isQuitting = true
    updater.install()
    return true
  }
  return false
}

/** A pretend update for DISSONANCE_SPLASH_DEMO: checks, downloads to 42% and stops there. */
function demoUpdater() {
  let state = { status: 'idle', version: null, percent: 0 }
  const listeners = new Set()
  const set = (next) => {
    state = { ...state, ...next }
    for (const listener of listeners) listener({ ...state })
  }
  return {
    enabled: true,
    getState: () => ({ ...state }),
    onChange: (listener) => (listeners.add(listener), () => listeners.delete(listener)),
    check() {
      set({ status: 'checking' })
      setTimeout(() => set({ status: 'downloading', version: '9.9.9', percent: 0 }), 600)
      ;[14, 27, 42].forEach((percent, i) => setTimeout(() => set({ status: 'downloading', percent }), 900 + i * 300))
      setTimeout(() => set({ status: 'idle' }), 4000)
      return Promise.resolve()
    },
  }
}

function createWindow() {
  const stateFile = path.join(app.getPath('userData'), 'window-state.json')
  const saved = loadWindowState(stateFile)
  const bounds = resolveBounds(
    saved,
    screen.getAllDisplays().map((display) => display.workArea),
  )

  const win = new BrowserWindow({
    ...bounds,
    minWidth: MIN_WIDTH,
    minHeight: MIN_HEIGHT,
    backgroundColor: '#1b1c20',
    // Windows: no native frame, the page draws the bar (window-controls.js). Elsewhere the native one stays.
    frame: !usesCustomTitleBar(),
    autoHideMenuBar: true,
    icon: path.join(__dirname, 'build', 'icon.png'),
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webSecurity: true,
      allowRunningInsecureContent: false,
      webviewTag: false,
      devTools: DEBUG,
    },
  })
  if (saved.isMaximized) win.maximize()

  // Persist size/position (debounced) and the final state on close.
  let saveTimer = null
  const persist = () => {
    if (win.isDestroyed() || win.isMinimized() || win.isFullScreen()) return
    saveWindowState(stateFile, { ...win.getNormalBounds(), isMaximized: win.isMaximized() })
  }
  const schedulePersist = () => {
    clearTimeout(saveTimer)
    saveTimer = setTimeout(persist, 500)
  }
  watchWindowState(win)
  // Ctrl+R / F5 reload the page (Ctrl+Shift+R / Ctrl+F5 ignore the cache), like Discord.
  // In debug runs the default menu already has them, so only the installed app needs this.
  win.webContents.on('before-input-event', (event, input) => {
    const kind = DEBUG ? null : reloadShortcut(input)
    if (!kind) return
    event.preventDefault()
    const contents = win.webContents
    // On the offline page a reload would only show it again: go back to the app instead.
    if (isLocalFile(contents.getURL(), OFFLINE_PAGE)) win.loadURL(policy.startUrl).catch(() => {})
    else if (kind === 'hard-reload') contents.reloadIgnoringCache()
    else contents.reload()
  })
  win.on('resize', schedulePersist)
  win.on('move', schedulePersist)
  win.on('maximize', schedulePersist)
  win.on('unmaximize', schedulePersist)
  win.on('close', (event) => {
    clearTimeout(saveTimer)
    persist()
    // Closing the window keeps the app running in the tray, unless the app is really exiting.
    if (!isQuitting && tray && settings.get('closeToTray')) {
      event.preventDefault()
      win.hide()
    }
  })
  // Windows is shutting down or logging off: a window that refuses to close would block it.
  win.on('session-end', () => {
    isQuitting = true
  })

  // Server down or no network: show a local page instead of a blank window.
  win.webContents.on('did-fail-load', (_event, errorCode, _description, validatedURL, isMainFrame) => {
    if (!isMainFrame || errorCode === ERR_ABORTED) return
    if (isLocalFile(validatedURL, OFFLINE_PAGE)) return // the offline page itself
    win.loadFile(OFFLINE_PAGE)
  })

  const target = pendingPath ? new URL(pendingPath, policy.appOrigin).toString() : policy.startUrl
  pendingPath = null
  // Failures are handled by 'did-fail-load' above; this only silences the rejected promise.
  win.loadURL(target).catch(() => {})
  return win
}

// Only the bundled offline page (and only its top frame) may ask for a retry.
ipcMain.on('dissonance:retry-load', (event) => {
  const frame = event.senderFrame
  if (!frame || frame.parent || !isLocalFile(frame.url, OFFLINE_PAGE)) return
  const win = BrowserWindow.fromWebContents(event.sender)
  if (win && !win.isDestroyed()) win.loadURL(policy.startUrl).catch(() => {})
})

// One window only: opening the app again focuses the existing one.
if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  // Windows needs this for notifications to show the app name and icon.
  app.setAppUserModelId(APP_ID)

  app.on('before-quit', () => {
    isQuitting = true
  })

  // dissonance:// links. Windows/Linux deliver them as a command-line argument
  // (second-instance when the app is running, process.argv on first launch);
  // macOS delivers them as an event, possibly before the app is ready.
  pendingPath = findDeepLink(process.argv)
  app.on('second-instance', (_event, argv) => {
    const link = findDeepLink(argv)
    if (link) return openAppPath(link)
    const win = mainWindow()
    if (win) showWindow(win)
  })
  app.on('open-url', (event, url) => {
    event.preventDefault()
    const link = parseDeepLink(url)
    if (link) openAppPath(link)
  })

  app.whenReady().then(async () => {
    // The default menu binds Ctrl+R / Ctrl+Shift+I, so production replaces it.
    // macOS keeps a minimal menu (no View menu): Cmd+C/V/X only work through an Edit menu.
    if (!DEBUG) {
      Menu.setApplicationMenu(
        process.platform === 'darwin'
          ? Menu.buildFromTemplate([{ role: 'appMenu' }, { role: 'editMenu' }, { role: 'windowMenu' }])
          : null,
      )
    }
    // Registering from a dev run would point the OS at electron.exe, so only installed builds do it.
    if (app.isPackaged) app.setAsDefaultProtocolClient(SCHEME.replace(':', ''))

    settings = createSettings(path.join(app.getPath('userData'), 'settings.json'))
    const overlay = createAnnotationOverlay(policy)
    configureSession(policy, () => settings.get('muteNotifications'), mainWindow, (video) => overlay.setSource(video))
    // Windows only: that is where WoW: Forever is found. The addon is installed on its own, with
    // no question, whether the game is already installed or gets installed later.
    wowAddon = createWowAddonWatcher({
      settings,
      findInstalled: findInstalledFlavorDirs,
      listWindows,
      findGameWindow,
      sourceDir: path.join(__dirname, 'addons', 'Dissonance'),
      log: (message) => console.warn(`[wow-addon] ${message}`),
    })
    const readCharacter = createCharacterReader({ getFlavorDir: () => wowAddon.getFlavorDir() })
    registerGameIpc(policy, {
      readWowCharacter: () => (settings.get('wowAddonEnabled') ? readCharacter() : null),
      wowAddonStatus: () => wowAddon.status(),
      updateWowAddon: () => wowAddon.update(),
    })
    if (process.platform === 'win32') wowAddon.start()
    registerUnreadIpc(policy)
    registerWindowControls(policy, OFFLINE_PAGE)
    const updater = createUpdater({
      autoUpdater,
      enabled: updatesSupported({ isPackaged: app.isPackaged, platform: process.platform, env: process.env }),
      feedUrl: feedUrlFor(policy.appOrigin),
      log: (message) => console.warn(`[updater] ${message}`),
    })
    // quitAndInstall closes the app for real: the close-to-tray handler must not stop it.
    autoUpdater.on('before-quit-for-update', () => {
      isQuitting = true
    })
    // The update window first: when it installs an update the app goes no further.
    if (await startupUpdate(updater)) return
    if (process.env.DISSONANCE_SPLASH_DEMO === '1') return app.quit()
    syncStartWithSystem()
    updater.start()
    tray = createTray({
      settings,
      updater,
      version: app.getVersion(),
      actions: {
        open: () => {
          const win = mainWindow()
          if (win) showWindow(win)
          else createWindow()
        },
        quit: () => app.quit(),
        setStartWithSystem,
        setWowAddon: (enabled) => {
          if (enabled && wowAddon) wowAddon.recheck()
        },
      },
    })
    createWindow()
    // Closed only now: with no window at all in between, the app would quit.
    if (splash && !splash.isDestroyed()) splash.destroy()
    splash = null
    app.on('activate', () => {
      const win = mainWindow()
      if (win) showWindow(win)
      else createWindow()
    })
  })

  app.on('window-all-closed', () => {
    app.quit()
  })
}
