'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { findGame, normalizeProcessName, parseTasklistCsv, parsePs } = require('./games')

test('normalizeProcessName strips paths and extensions', () => {
  assert.equal(normalizeProcessName('C:\\Games\\Steam\\cs2.exe'), 'cs2')
  assert.equal(normalizeProcessName('/Applications/Minecraft.app'), 'minecraft')
  assert.equal(normalizeProcessName('  Dota2.EXE '), 'dota2')
  assert.equal(normalizeProcessName(null), '')
})

test('findGame recognises known games and ignores everything else', () => {
  assert.equal(findGame(['explorer.exe', 'chrome.exe', 'cs2.exe']), 'Counter-Strike 2')
  assert.equal(findGame(['/usr/bin/zsh', '/Applications/Minecraft.app']), 'Minecraft')
  assert.equal(findGame(['explorer.exe', 'AION2.exe']), 'AION 2')
  assert.equal(findGame(['chrome.exe', 'Code.exe']), null)
  assert.equal(findGame([]), null)
})

test('generic or inherited-property names are never reported', () => {
  assert.equal(findGame(['javaw.exe']), null)
  assert.equal(findGame(['constructor', '__proto__', 'toString']), null)
})

test('parseTasklistCsv and parsePs extract process names', () => {
  const csv = '"System Idle Process","0","Services","0","8 K"\r\n"cs2.exe","1234","Console","1","1 K"\r\n'
  assert.deepEqual(parseTasklistCsv(csv), ['System Idle Process', 'cs2.exe'])
  assert.deepEqual(parsePs('/sbin/launchd\n  /Applications/Terraria.app/Contents/MacOS/Terraria \n\n'), [
    '/sbin/launchd',
    '/Applications/Terraria.app/Contents/MacOS/Terraria',
  ])
})
