'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const Module = require('node:module')

// window-controls.js needs Electron only for IPC registration; the logic under test does not.
const originalLoad = Module._load
Module._load = function (request, ...rest) {
  if (request === 'electron') return { BrowserWindow: {}, ipcMain: {} }
  return originalLoad.call(this, request, ...rest)
}
const { usesCustomTitleBar, windowState, runWindowAction } = require('./window-controls')
Module._load = originalLoad

function fakeWindow({ maximized = false } = {}) {
  const calls = []
  return {
    calls,
    isMaximized: () => maximized,
    isFullScreen: () => false,
    isFocused: () => true,
    minimize: () => calls.push('minimize'),
    maximize: () => calls.push('maximize'),
    unmaximize: () => calls.push('unmaximize'),
    close: () => calls.push('close'),
  }
}

test('only Windows draws its own title bar', () => {
  assert.equal(usesCustomTitleBar('win32'), true)
  assert.equal(usesCustomTitleBar('darwin'), false)
  assert.equal(usesCustomTitleBar('linux'), false)
})

test('the three buttons act on the window', () => {
  const win = fakeWindow()
  assert.equal(runWindowAction(win, 'minimize'), true)
  assert.equal(runWindowAction(win, 'close'), true)
  assert.equal(runWindowAction(win, 'toggle-maximize'), true)
  assert.deepEqual(win.calls, ['minimize', 'close', 'maximize'])
})

test('the maximise button restores a maximised window', () => {
  const win = fakeWindow({ maximized: true })
  runWindowAction(win, 'toggle-maximize')
  assert.deepEqual(win.calls, ['unmaximize'])
})

test('unknown actions do nothing', () => {
  const win = fakeWindow()
  for (const bad of ['quit', 'destroy', '', null, undefined, 5, {}]) {
    assert.equal(runWindowAction(win, bad), false, String(bad))
  }
  assert.deepEqual(win.calls, [])
})

test('windowState reports what the bar needs', () => {
  const state = windowState(fakeWindow({ maximized: true }))
  assert.equal(state.maximized, true)
  assert.equal(state.fullscreen, false)
  assert.equal(state.focused, true)
  assert.equal(typeof state.customTitleBar, 'boolean')
})
