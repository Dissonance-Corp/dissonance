'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { loadWindowState, saveWindowState, resolveBounds } = require('./window-state')

function tmpFile() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dissonance-ws-'))
  return path.join(dir, 'nested', 'window-state.json')
}

test('missing file yields defaults', () => {
  const state = loadWindowState(path.join(os.tmpdir(), 'does-not-exist-dissonance.json'))
  assert.deepEqual(state, { width: 1280, height: 800, isMaximized: false })
})

test('corrupt file yields defaults', () => {
  const file = tmpFile()
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, '{not json')
  assert.deepEqual(loadWindowState(file), { width: 1280, height: 800, isMaximized: false })
})

test('save then load round-trips and creates the directory', () => {
  const file = tmpFile()
  assert.equal(saveWindowState(file, { x: 10, y: 20, width: 1000, height: 700, isMaximized: true }), true)
  assert.deepEqual(loadWindowState(file), { x: 10, y: 20, width: 1000, height: 700, isMaximized: true })
  assert.equal(fs.existsSync(`${file}.tmp`), false)
})

test('sizes below the minimum are raised and bad types ignored', () => {
  const file = tmpFile()
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, JSON.stringify({ width: 100, height: 'x', x: 'a', y: 5, isMaximized: 'yes' }))
  assert.deepEqual(loadWindowState(file), { width: 900, height: 800, isMaximized: false })
})

test('position is kept when the window is visible on a display', () => {
  const areas = [{ x: 0, y: 0, width: 1920, height: 1040 }]
  assert.deepEqual(resolveBounds({ x: 100, y: 50, width: 1280, height: 800 }, areas), {
    x: 100,
    y: 50,
    width: 1280,
    height: 800,
  })
})

test('position is dropped when its monitor is gone', () => {
  const areas = [{ x: 0, y: 0, width: 1920, height: 1040 }]
  assert.deepEqual(resolveBounds({ x: 3000, y: 100, width: 1280, height: 800 }, areas), {
    width: 1280,
    height: 800,
  })
})

test('position on a second monitor is kept while it exists', () => {
  const areas = [
    { x: 0, y: 0, width: 1920, height: 1040 },
    { x: 1920, y: 0, width: 1920, height: 1040 },
  ]
  const bounds = resolveBounds({ x: 2000, y: 40, width: 1280, height: 800 }, areas)
  assert.equal(bounds.x, 2000)
  assert.equal(bounds.y, 40)
})

test('no saved position leaves the OS to centre the window', () => {
  const bounds = resolveBounds({ width: 1280, height: 800 }, [{ x: 0, y: 0, width: 1920, height: 1040 }])
  assert.deepEqual(bounds, { width: 1280, height: 800 })
})
