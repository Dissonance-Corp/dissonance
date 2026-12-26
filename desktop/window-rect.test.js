'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { EventEmitter } = require('node:events')
const { createWindowTracker } = require('./window-rect')

function fakeHelper() {
  const child = new EventEmitter()
  child.stdout = new EventEmitter()
  child.stdout.setEncoding = () => {}
  child.stdin = new EventEmitter()
  child.written = []
  child.stdin.write = (text) => child.written.push(text)
  child.stdin.end = () => {}
  child.killed = false
  child.kill = () => {
    child.killed = true
  }
  return child
}

test('does nothing off Windows or for a bad handle', async () => {
  const spawn = () => assert.fail('must not start')
  assert.equal(await createWindowTracker({ spawn, platform: 'linux' }).query('12'), null)
  assert.equal(await createWindowTracker({ spawn, platform: 'win32' }).query('12; calc'), null)
})

test('sends one handle per line and answers in order, even across chunks', async () => {
  const child = fakeHelper()
  let spawned = 0
  const tracker = createWindowTracker({
    platform: 'win32',
    spawn: (cmd, args) => {
      spawned++
      assert.equal(cmd, 'powershell.exe')
      assert.ok(args.includes('-EncodedCommand'))
      return child
    },
  })
  const first = tracker.query('11')
  const second = tracker.query('22')
  assert.deepEqual(child.written, ['11\n', '22\n'])
  child.stdout.emit('data', 'gone\nico')
  child.stdout.emit('data', 'nic\n')
  assert.equal(await first, 'gone')
  assert.equal(await second, 'iconic')
  assert.equal(spawned, 1)
  tracker.stop()
  assert.equal(child.killed, true)
})

test('answers null when the helper dies, and starts a new one afterwards', async () => {
  const children = []
  const tracker = createWindowTracker({
    platform: 'win32',
    spawn: () => {
      const child = fakeHelper()
      children.push(child)
      return child
    },
  })
  const pending = tracker.query('5')
  children[0].emit('exit')
  assert.equal(await pending, null)

  const next = tracker.query('6')
  assert.equal(children.length, 2)
  children[1].stdout.emit('data', 'gone\n')
  assert.equal(await next, 'gone')
  tracker.stop()
})

test('answers null when the helper cannot be started', async () => {
  const tracker = createWindowTracker({
    platform: 'win32',
    spawn: () => {
      throw new Error('ENOENT')
    },
  })
  assert.equal(await tracker.query('5'), null)
})
