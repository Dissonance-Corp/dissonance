'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { defaultSettings, loadSettings, createSettings } = require('./settings')

function tempFile() {
  return path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'dissonance-settings-')), 'nested', 'settings.json')
}

test('defaults: close-to-tray on, except on Linux', () => {
  assert.deepEqual(defaultSettings('win32'), {
    closeToTray: true,
    startWithSystem: false,
    muteNotifications: false,
    wowAddonEnabled: true,
  })
  assert.equal(defaultSettings('darwin').closeToTray, true)
  assert.equal(defaultSettings('linux').closeToTray, false)
})

test('a missing or corrupt file yields the defaults', () => {
  const file = tempFile()
  assert.deepEqual(loadSettings(file, 'win32'), defaultSettings('win32'))
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, '{not json')
  assert.deepEqual(loadSettings(file, 'win32'), defaultSettings('win32'))
})

test('invalid values and unknown keys are ignored on load', () => {
  const file = tempFile()
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, JSON.stringify({ closeToTray: 'yes', startWithSystem: true, evil: true }))
  const loaded = loadSettings(file, 'win32')
  assert.equal(loaded.closeToTray, true) // fell back to the default
  assert.equal(loaded.startWithSystem, true)
  assert.equal('evil' in loaded, false)
})

test('set persists across loads and rejects bad input', () => {
  const file = tempFile()
  const settings = createSettings(file, 'win32')
  assert.equal(settings.set('muteNotifications', true), true)
  assert.equal(settings.set('closeToTray', false), true)
  assert.equal(settings.set('nope', true), false)
  assert.equal(settings.set('closeToTray', 'false'), false)
  assert.equal(settings.get('closeToTray'), false)

  const reloaded = createSettings(file, 'win32')
  assert.equal(reloaded.get('muteNotifications'), true)
  assert.equal(reloaded.get('closeToTray'), false)
})
