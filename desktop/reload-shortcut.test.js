'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { reloadShortcut } = require('./reload-shortcut')

const key = (overrides) => ({ type: 'keyDown', key: 'r', control: false, meta: false, shift: false, alt: false, ...overrides })

test('Ctrl+R and F5 reload', () => {
  assert.equal(reloadShortcut(key({ control: true }), 'win32'), 'reload')
  assert.equal(reloadShortcut(key({ control: true, key: 'R' }), 'linux'), 'reload')
  assert.equal(reloadShortcut(key({ key: 'F5' }), 'win32'), 'reload')
})

test('Ctrl+Shift+R, Ctrl+F5 and Shift+F5 reload ignoring the cache', () => {
  assert.equal(reloadShortcut(key({ control: true, shift: true, key: 'R' }), 'win32'), 'hard-reload')
  assert.equal(reloadShortcut(key({ key: 'F5', control: true }), 'win32'), 'hard-reload')
  assert.equal(reloadShortcut(key({ key: 'F5', shift: true }), 'win32'), 'hard-reload')
})

test('macOS uses Cmd, not Ctrl', () => {
  assert.equal(reloadShortcut(key({ meta: true }), 'darwin'), 'reload')
  assert.equal(reloadShortcut(key({ meta: true, shift: true }), 'darwin'), 'hard-reload')
  assert.equal(reloadShortcut(key({ control: true }), 'darwin'), null)
  assert.equal(reloadShortcut(key({ meta: true }), 'win32'), null)
})

test('plain R, other keys, key releases and auto-repeat do nothing', () => {
  assert.equal(reloadShortcut(key({}), 'win32'), null)
  assert.equal(reloadShortcut(key({ control: true, key: 'e' }), 'win32'), null)
  assert.equal(reloadShortcut(key({ control: true, type: 'keyUp' }), 'win32'), null)
  assert.equal(reloadShortcut(key({ control: true, isAutoRepeat: true }), 'win32'), null)
  assert.equal(reloadShortcut(null, 'win32'), null)
})

test('AltGr (reported as Ctrl+Alt) is a character, not a shortcut', () => {
  assert.equal(reloadShortcut(key({ control: true, alt: true }), 'win32'), null)
})
