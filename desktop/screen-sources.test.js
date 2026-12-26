'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { describeSources, resolveChoice, usesSystemPortal, MAX_NAME } = require('./screen-sources')

const image = (url) => ({ isEmpty: () => false, toDataURL: () => url, resize: () => image(`${url}-small`) })
const emptyImage = { isEmpty: () => true, toDataURL: () => 'never' }

const sources = [
  { id: 'window:11:0', name: 'Jogo', thumbnail: image('t-w1'), appIcon: image('i-w1') },
  { id: 'screen:1:0', name: 'Entire Screen', thumbnail: image('t-s1'), appIcon: null },
  { id: 'window:22:0', name: 'Dissonance — seletor', thumbnail: emptyImage, appIcon: null },
  { id: 'screen:2:0', name: 'Screen 2', thumbnail: image('t-s2'), appIcon: null },
]

test('describeSources lists screens first with friendly names', () => {
  const list = describeSources(sources)
  assert.deepEqual(
    list.map((s) => [s.kind, s.name]),
    [
      ['screen', 'Tela 1'],
      ['screen', 'Tela 2'],
      ['window', 'Jogo'],
      ['window', 'Dissonance — seletor'],
    ],
  )
  assert.equal(list[0].thumbnail, 't-s1')
  assert.equal(list[2].icon, 'i-w1-small')
})

test('describeSources skips entries without an id and tolerates empty images', () => {
  assert.equal(describeSources([{ name: 'sem id', thumbnail: emptyImage }]).length, 0)
  assert.equal(describeSources([sources[2]])[0].thumbnail, '')
})

test('describeSources bounds names and fills in missing ones', () => {
  const [long, unnamed] = describeSources([
    { id: 'window:1:0', name: 'x'.repeat(500), thumbnail: emptyImage },
    { id: 'window:2:0', name: '', thumbnail: emptyImage },
  ])
  assert.equal(long.name.length, MAX_NAME)
  assert.equal(unnamed.name, 'Janela sem título')
})

test('resolveChoice accepts only offered sources', () => {
  const opts = { platform: 'win32', audioRequested: true }
  assert.equal(resolveChoice({ id: 'screen:9:0', audio: false }, sources, opts), null)
  assert.equal(resolveChoice({ id: 42 }, sources, opts), null)
  assert.equal(resolveChoice(null, sources, opts), null)
  assert.equal(resolveChoice('screen:1:0', sources, opts), null)
  assert.equal(resolveChoice({ id: 'screen:1:0' }, sources, opts).video, sources[1])
})

test('system audio needs Windows, a page that asked for audio, and the checkbox', () => {
  const choice = { id: 'screen:1:0', audio: true }
  assert.equal(resolveChoice(choice, sources, { platform: 'win32', audioRequested: true }).audio, 'loopback')
  assert.equal('audio' in resolveChoice(choice, sources, { platform: 'win32', audioRequested: false }), false)
  assert.equal('audio' in resolveChoice(choice, sources, { platform: 'darwin', audioRequested: true }), false)
  assert.equal('audio' in resolveChoice({ ...choice, audio: false }, sources, { platform: 'win32', audioRequested: true }), false)
  assert.equal('audio' in resolveChoice({ ...choice, audio: 'yes' }, sources, { platform: 'win32', audioRequested: true }), false)
})

test('a window is never shared with audio: the loopback would carry the whole system', () => {
  const opts = { platform: 'win32', audioRequested: true }
  assert.equal('audio' in resolveChoice({ id: 'window:11:0', audio: true }, sources, opts), false)
  assert.equal(resolveChoice({ id: 'window:11:0', audio: true }, sources, opts).video, sources[0])
})

test('usesSystemPortal only on Linux Wayland', () => {
  assert.equal(usesSystemPortal('linux', { XDG_SESSION_TYPE: 'wayland' }), true)
  assert.equal(usesSystemPortal('linux', { XDG_SESSION_TYPE: 'x11' }), false)
  assert.equal(usesSystemPortal('win32', { XDG_SESSION_TYPE: 'wayland' }), false)
})
