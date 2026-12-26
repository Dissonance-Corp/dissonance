'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { runStartupUpdate } = require('./startup-update')

/** An updater like updater.js, driven by hand. */
function fakeUpdater({ enabled = true } = {}) {
  let state = { status: 'idle', version: null, percent: 0 }
  const listeners = new Set()
  return {
    enabled,
    checks: 0,
    set(next) {
      state = { ...state, ...next }
      for (const l of listeners) l({ ...state })
    },
    getState: () => ({ ...state }),
    onChange(l) {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    check() {
      this.checks += 1
      if (enabled && state.status === 'idle') this.set({ status: 'checking' })
      return Promise.resolve()
    },
  }
}

/** Timers that only fire when the test says so. */
function clock() {
  let t = 0
  const timers = []
  return {
    now: () => t,
    setTimer: (fn, ms) => {
      const timer = { at: t + ms, fn }
      timers.push(timer)
      return timer
    },
    clearTimer: (timer) => {
      const i = timers.indexOf(timer)
      if (i >= 0) timers.splice(i, 1)
    },
    advance(ms) {
      t += ms
      for (const timer of timers.filter((x) => x.at <= t)) {
        timers.splice(timers.indexOf(timer), 1)
        timer.fn()
      }
    },
  }
}

const tick = () => new Promise((resolve) => setImmediate(resolve))

function start(updater, c = clock()) {
  const shown = []
  const result = runStartupUpdate({ updater, show: (s) => shown.push(s), now: c.now, setTimer: c.setTimer, clearTimer: c.clearTimer })
  return { result, shown, c }
}

test('no update: shows "starting" and opens the app after the minimum time', async () => {
  const updater = fakeUpdater()
  const { result, shown, c } = start(updater)
  await tick()
  updater.set({ status: 'idle' })
  assert.deepEqual(shown.map((s) => s.phase), ['checking', 'starting'])
  c.advance(899)
  let outcome = null
  result.then((o) => (outcome = o))
  await tick()
  assert.equal(outcome, null, 'still on screen before 900 ms')
  c.advance(1)
  assert.equal(await result, 'open')
})

test('an update: follows the download, then asks to install', async () => {
  const updater = fakeUpdater()
  const { result, shown, c } = start(updater)
  await tick()
  updater.set({ status: 'downloading', version: '0.4.0', percent: 0 })
  c.advance(10_000) // past the check timeout: a running download is waited for
  updater.set({ status: 'downloading', percent: 42 })
  updater.set({ status: 'ready', percent: 100 })
  c.advance(1000)
  assert.equal(await result, 'install')
  assert.deepEqual(
    shown.map((s) => `${s.phase}:${s.percent}`),
    ['checking:0', 'downloading:0', 'downloading:42', 'installing:100'],
  )
  assert.equal(shown.at(-1).version, '0.4.0')
})

test('a server that does not answer: opens after the timeout', async () => {
  const updater = fakeUpdater()
  const { result, c } = start(updater)
  await tick()
  c.advance(6000)
  c.advance(1000)
  assert.equal(await result, 'open')
  updater.set({ status: 'ready' }) // the background download finishing later changes nothing here
})

test('an error during the download opens the app', async () => {
  const updater = fakeUpdater()
  const { result, c } = start(updater)
  await tick()
  updater.set({ status: 'downloading', percent: 10 })
  updater.set({ status: 'idle' })
  c.advance(1000)
  assert.equal(await result, 'open')
})

test('a disabled updater opens the app straight away', async () => {
  const updater = fakeUpdater({ enabled: false })
  const { result, shown, c } = start(updater)
  await tick()
  c.advance(900)
  assert.equal(await result, 'open')
  assert.equal(shown.at(-1).phase, 'starting')
})
