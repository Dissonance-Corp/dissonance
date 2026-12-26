'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { parseWindowList, findGameWindow, sourceForWindow } = require('./game-window')
const { createGameShare, SEEN_TTL_MS, ARM_TTL_MS } = require('./game-share')

const wow = { pid: 10, name: 'Wow', path: 'C:\\Games\\WoW\\Wow.exe', hwnd: 395212, title: 'World of Warcraft' }
const chrome = { pid: 11, name: 'chrome', path: 'C:\\Chrome\\chrome.exe', hwnd: 100, title: 'Google' }

test('parseWindowList accepts an array, a single object and garbage', () => {
  assert.deepEqual(parseWindowList(JSON.stringify([wow, chrome])).map((e) => e.name), ['Wow', 'chrome'])
  assert.equal(parseWindowList(JSON.stringify(wow)).length, 1) // PowerShell prints one object without []
  assert.deepEqual(parseWindowList(''), [])
  assert.deepEqual(parseWindowList('not json'), [])
  assert.deepEqual(parseWindowList('null'), [])
})

test('parseWindowList drops entries without a name or a valid window handle', () => {
  const out = parseWindowList(
    JSON.stringify([{ ...wow, name: '' }, { ...wow, hwnd: 0 }, { ...wow, hwnd: 'x' }, { ...wow, path: null, title: null }]),
  )
  assert.equal(out.length, 1)
  assert.equal(out[0].path, '')
  assert.equal(out[0].title, '')
})

test('findGameWindow returns the known game and ignores other windows', () => {
  const found = findGameWindow([chrome, wow])
  assert.equal(found.game, 'World of Warcraft')
  assert.equal(found.hwnd, 395212)
  assert.equal(found.path, wow.path)
  assert.equal(findGameWindow([chrome]), null)
  assert.equal(findGameWindow([]), null)
})

test('sourceForWindow matches the Windows capturer id by window handle', () => {
  const sources = [{ id: 'screen:0:0' }, { id: 'window:395212:0' }, { id: 'window:3952120:0' }]
  assert.equal(sourceForWindow(sources, 395212).id, 'window:395212:0')
  assert.equal(sourceForWindow(sources, 39521), undefined) // no prefix collisions
  assert.equal(sourceForWindow(sources, 0), undefined)
  assert.equal(sourceForWindow(sources, NaN), undefined)
})

test('a game share is armed only after a recent detection and is used once', () => {
  let t = 1000
  const share = createGameShare(() => t)
  assert.equal(share.arm(), false) // nothing detected yet
  share.remember({ hwnd: 7 })
  assert.equal(share.arm(), true)
  assert.deepEqual(share.consume(), { hwnd: 7, at: 1000 })
  assert.equal(share.consume(), null) // already used
})

test('a stale detection or a stale arm is refused', () => {
  let t = 0
  const share = createGameShare(() => t)
  share.remember({ hwnd: 7 })
  t = SEEN_TTL_MS + 1
  assert.equal(share.arm(), false)

  share.remember({ hwnd: 7 })
  assert.equal(share.arm(), true)
  t += ARM_TTL_MS + 1
  assert.equal(share.consume(), null)
})

test('losing the game cancels a pending share', () => {
  const share = createGameShare(() => 0)
  share.remember({ hwnd: 7 })
  share.arm()
  share.remember(null)
  assert.equal(share.consume(), null)
  assert.equal(share.arm(), false)
})
