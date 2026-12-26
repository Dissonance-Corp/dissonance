'use strict'

// Minimal, read-only bridge between the Dissonance web app and the desktop shell.
const { contextBridge, ipcRenderer } = require('electron')

// Buttons of the custom title bar (Windows). The main process checks who is asking.
const windowControls = {
  /** Resolves to { customTitleBar, maximized, fullscreen, focused }, or null. */
  getWindowState: () => ipcRenderer.invoke('dissonance:window-state'),
  /** 'minimize' | 'toggle-maximize' | 'close' */
  windowAction: (action) => {
    if (typeof action === 'string') ipcRenderer.send('dissonance:window-action', action)
  },
  /** Calls back whenever the window is maximised, restored, fullscreened or changes focus. Returns the way to stop. */
  onWindowState: (callback) => {
    if (typeof callback !== 'function') return () => {}
    const listener = (_event, state) => callback(state)
    ipcRenderer.on('dissonance:window-state', listener)
    return () => ipcRenderer.removeListener('dissonance:window-state', listener)
  },
}

// The same preload runs on the remote app and on the local offline page, so it
// exposes only what the current page needs.
if (location.protocol === 'file:') {
  contextBridge.exposeInMainWorld('dissonanceOffline', {
    retry: () => ipcRenderer.send('dissonance:retry-load'),
    ...windowControls,
  })
} else {
  contextBridge.exposeInMainWorld('dissonanceDesktop', {
    isDesktop: true,
    /** Resolves to the name of a known game that is running, or null. */
    getCurrentGame: () => ipcRenderer.invoke('dissonance:current-game'),
    /** Windows. Resolves to { game, icon } for a known game with a window, or null. */
    getGameShareInfo: () => ipcRenderer.invoke('dissonance:game-share-info'),
    /** Resolves to the World of Warcraft: Forever character the addon saved, or null. */
    getWowCharacter: () => ipcRenderer.invoke('dissonance:wow-character'),
    /** Resolves to { outdated, installed, bundled }: the addon in the game is older than the one shipped with the app. */
    getWowAddonStatus: () => ipcRenderer.invoke('dissonance:wow-addon-status'),
    /** Installs the newer addon into the game. Resolves to true when it was updated. */
    updateWowAddon: () => ipcRenderer.invoke('dissonance:wow-addon-update'),
    /** Makes the next screen share go straight to that game's window. Resolves to false when it is gone. */
    armGameShare: () => ipcRenderer.invoke('dissonance:game-share-arm'),
    /** Shows the unread-message count on the app icon (the main process validates it). */
    setUnreadCount: (count) => {
      if (typeof count === 'number') ipcRenderer.send('dissonance:set-unread', count)
    },
    /** Shows viewers' drawings over the screen being shared (Windows). Resolves to false when unavailable. */
    startAnnotationOverlay: (videoAspect, videoWidth, videoHeight) =>
      ipcRenderer.invoke('dissonance:overlay-start', Number(videoAspect) || 0, Number(videoWidth) || 0, Number(videoHeight) || 0),
    stopAnnotationOverlay: () => ipcRenderer.send('dissonance:overlay-stop'),
    /** { type: 'stroke', stroke } or { type: 'clear' }; the main process validates it. */
    sendAnnotation: (event) => ipcRenderer.send('dissonance:overlay-event', event),
    ...windowControls,
  })
}
