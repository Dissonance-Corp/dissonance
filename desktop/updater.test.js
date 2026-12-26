'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { EventEmitter } = require('node:events')
const { createUpdater, feedUrlFor, updatesSupported } = require('./updater')

function fakeAutoUpdater({ check = () => Promise.resolve(null) } = {}) {
  const emitter = new EventEmitter()
  emitter.calls = { check: 0, install: 0 }
  emitter.checkForUpdates = () => {
    emitter.calls.check += 1
    return check(emitter)
  }
  emitter.quitAndInstall = (...args) => {
    emitter.calls.install += 1
    emitter.installArgs = args
  }
  return emitter
}

test('a disabled updater never touches electron-updater', async () => {
  const au = fakeAutoUpdater()
  const updater = createUpdater({ autoUpdater: au, enabled: false })
  await updater.check()
  updater.install()
  updater.start()
  assert.equal(au.calls.check, 0)
  assert.equal(au.calls.install, 0)
  assert.equal(au.listenerCount('error'), 0)
  assert.equal(updater.getState().status, 'idle')
})

test('updates come from the given server feed, never from GitHub', () => {
  const au = fakeAutoUpdater()
  au.setFeedURL = (options) => {
    au.feed = options
  }
  createUpdater({ autoUpdater: au, enabled: true, feedUrl: 'https://example.test/api/desktop/feed/electron' })
  assert.deepEqual(au.feed, { provider: 'generic', url: 'https://example.test/api/desktop/feed/electron' })
  assert.equal(au.disableDifferentialDownload, true)
})

test('a disabled updater does not set a feed', () => {
  const au = fakeAutoUpdater()
  au.setFeedURL = () => assert.fail('feed set while disabled')
  createUpdater({ autoUpdater: au, enabled: false, feedUrl: 'https://example.test/feed' })
})

test('the feed lives under the app origin', () => {
  assert.equal(feedUrlFor('https://www.dissonance.com.br'), 'https://www.dissonance.com.br/api/desktop/feed/electron')
  assert.equal(feedUrlFor('http://localhost:4000/'), 'http://localhost:4000/api/desktop/feed/electron')
})

test('enabling it downloads in the background and installs on quit', () => {
  const au = fakeAutoUpdater()
  createUpdater({ autoUpdater: au, enabled: true })
  assert.equal(au.autoDownload, true)
  assert.equal(au.autoInstallOnAppQuit, true)
  assert.equal(au.allowPrerelease, false)
})

test('walks through checking, downloading and ready', async () => {
  const au = fakeAutoUpdater({
    check: (e) => {
      e.emit('checking-for-update')
      e.emit('update-available', { version: '1.2.3' })
      e.emit('download-progress', { percent: 42.4 })
      e.emit('update-downloaded', { version: '1.2.3' })
      return Promise.resolve({})
    },
  })
  const updater = createUpdater({ autoUpdater: au, enabled: true })
  const seen = []
  updater.onChange((s) => seen.push(s.status))
  await updater.check()
  assert.deepEqual(seen, ['checking', 'checking', 'downloading', 'downloading', 'ready'])
  assert.deepEqual(updater.getState(), { status: 'ready', version: '1.2.3', percent: 100 })
})

test('no update available returns to idle', async () => {
  const au = fakeAutoUpdater({
    check: (e) => {
      e.emit('checking-for-update')
      e.emit('update-not-available', {})
      return Promise.resolve({})
    },
  })
  const updater = createUpdater({ autoUpdater: au, enabled: true })
  await updater.check()
  assert.equal(updater.getState().status, 'idle')
})

test('download progress is clamped to 0-100 and rounded', () => {
  const au = fakeAutoUpdater()
  const updater = createUpdater({ autoUpdater: au, enabled: true })
  au.emit('download-progress', { percent: 250 })
  assert.equal(updater.getState().percent, 100)
  au.emit('download-progress', { percent: -5 })
  assert.equal(updater.getState().percent, 0)
  au.emit('download-progress', {})
  assert.equal(updater.getState().percent, 0)
  au.emit('download-progress', { percent: 33.6 })
  assert.equal(updater.getState().percent, 34)
})

test('a failed check goes back to idle, logs, and does not throw', async () => {
  const logs = []
  const au = fakeAutoUpdater({ check: () => Promise.reject(new Error('offline')) })
  const updater = createUpdater({ autoUpdater: au, enabled: true, log: (m) => logs.push(m) })
  await updater.check()
  assert.equal(updater.getState().status, 'idle')
  assert.match(logs[0], /offline/)
})

test('an error event while downloading goes back to idle so the next check retries', () => {
  const au = fakeAutoUpdater()
  const updater = createUpdater({ autoUpdater: au, enabled: true, log: () => {} })
  au.emit('update-available', { version: '2.0.0' })
  au.emit('error', new Error('network'))
  assert.equal(updater.getState().status, 'idle')
})

test('an error after the update is ready does not lose the ready state', () => {
  const au = fakeAutoUpdater()
  const updater = createUpdater({ autoUpdater: au, enabled: true, log: () => {} })
  au.emit('update-downloaded', { version: '2.0.0' })
  au.emit('error', new Error('late'))
  assert.equal(updater.getState().status, 'ready')
})

test('check does nothing while a check or download is already running or ready', async () => {
  const au = fakeAutoUpdater({ check: () => new Promise(() => {}) }) // never settles
  const updater = createUpdater({ autoUpdater: au, enabled: true })
  updater.check()
  await updater.check()
  await updater.check()
  assert.equal(au.calls.check, 1)

  au.emit('update-downloaded', { version: '2.0.0' })
  await updater.check()
  assert.equal(au.calls.check, 1)
})

test('install runs only when an update is ready', () => {
  const au = fakeAutoUpdater()
  const updater = createUpdater({ autoUpdater: au, enabled: true })
  updater.install()
  assert.equal(au.calls.install, 0)
  au.emit('update-downloaded', { version: '2.0.0' })
  updater.install()
  assert.equal(au.calls.install, 1)
  assert.deepEqual(au.installArgs, [true, true], 'silent, and the new version opens afterwards')
})

test('onChange returns an unsubscribe function', () => {
  const au = fakeAutoUpdater()
  const updater = createUpdater({ autoUpdater: au, enabled: true })
  let count = 0
  const off = updater.onChange(() => (count += 1))
  au.emit('checking-for-update')
  off()
  au.emit('update-not-available', {})
  assert.equal(count, 1)
})

test('start schedules a first check and a periodic one, both unref-ed', async () => {
  const au = fakeAutoUpdater()
  const timers = []
  const make = (kind) => (fn, ms) => {
    const handle = { kind, fn, ms, unrefed: false, unref() { this.unrefed = true } }
    timers.push(handle)
    return handle
  }
  const updater = createUpdater({ autoUpdater: au, enabled: true, setTimer: make('once'), setRepeat: make('repeat') })
  updater.start()
  assert.deepEqual(timers.map((t) => [t.kind, t.unrefed]), [['once', true], ['repeat', true]])
  assert.ok(timers[0].ms < timers[1].ms)
  await timers[0].fn()
  assert.equal(au.calls.check, 1)
})

test('updatesSupported: only installed builds, and on Linux only the AppImage', () => {
  assert.equal(updatesSupported({ isPackaged: false, platform: 'win32', env: {} }), false)
  assert.equal(updatesSupported({ isPackaged: true, platform: 'win32', env: {} }), true)
  assert.equal(updatesSupported({ isPackaged: true, platform: 'darwin', env: {} }), true)
  assert.equal(updatesSupported({ isPackaged: true, platform: 'linux', env: {} }), false)
  assert.equal(updatesSupported({ isPackaged: true, platform: 'linux', env: { APPIMAGE: '/x.AppImage' } }), true)
})
