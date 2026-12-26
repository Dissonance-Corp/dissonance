'use strict'

// Bridge for the drawing overlay window only (overlay.html): it just receives strokes.
const { contextBridge, ipcRenderer } = require('electron')

contextBridge.exposeInMainWorld('dissonanceOverlay', {
  onEvent: (callback) => {
    if (typeof callback !== 'function') return
    ipcRenderer.on('dissonance:overlay-event', (_event, payload) => callback(payload))
  },
})
