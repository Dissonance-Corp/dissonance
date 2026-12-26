'use strict'

// Bridge for the screen-share picker window only (screen-picker.html).
const { contextBridge, ipcRenderer } = require('electron')

contextBridge.exposeInMainWorld('dissonancePicker', {
  /** Resolves to { sources, canShareAudio }. */
  init: () => ipcRenderer.invoke('dissonance:picker-init'),
  choose: (id, audio) => {
    if (typeof id === 'string') ipcRenderer.send('dissonance:picker-choose', { id, audio: audio === true })
  },
  cancel: () => ipcRenderer.send('dissonance:picker-cancel'),
})
