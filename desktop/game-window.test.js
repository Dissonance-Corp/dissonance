'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const { currentGame, findGameWindow, steamGameOf } = require('./game-window')

const wowWindow = { name: 'Wow', hwnd: 10, path: 'C:\\Games\\_forever_\\Wow.exe', title: 'World of Warcraft', pid: 1 }
const AION = 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\AION2\\Aion2\\Binaries\\Win64\\AION2.exe'

test('the game with a window wins over one only running in the background', () => {
  // Roblox comes first in the process list, but only WoW is on screen.
  assert.equal(currentGame([wowWindow], ['RobloxPlayerBeta.exe', 'Wow.exe']), 'World of Warcraft')
})

test('without a game window it falls back to the process list', () => {
  assert.equal(currentGame([], ['explorer.exe', 'RobloxPlayerBeta.exe']), 'Roblox')
  assert.equal(currentGame([{ name: 'notepad', hwnd: 2, path: '', title: 'x', pid: 2 }], ['cs2.exe']), 'Counter-Strike 2')
})

test('nothing known running: no game', () => {
  assert.equal(currentGame([], ['explorer.exe']), null)
})

test('steamGameOf names a Steam game after its library folder, on any drive or separator', () => {
  assert.equal(steamGameOf(AION), 'AION2')
  assert.equal(steamGameOf('D:/SteamLibrary/steamapps/common/Valheim/valheim.exe'), 'Valheim')
  assert.equal(steamGameOf('E:\\Jogos\\SteamLibrary\\SteamApps\\Common\\Wardogs\\Wardogs.exe'), 'Wardogs')
})

test('steamGameOf ignores tools in the Steam library and anything outside it', () => {
  assert.equal(steamGameOf('C:\\Program Files (x86)\\Steam\\steamapps\\common\\Aseprite\\Aseprite.exe'), null)
  assert.equal(steamGameOf('C:\\Program Files (x86)\\Steam\\steamapps\\common\\wallpaper_engine\\wallpaper64.exe'), null)
  assert.equal(steamGameOf('C:\\Program Files (x86)\\Steam\\steam.exe'), null)
  assert.equal(steamGameOf('C:\\Windows\\notepad.exe'), null)
  assert.equal(steamGameOf(''), null)
  assert.equal(steamGameOf(undefined), null)
})

test('a window from the Steam library counts as a game; a known game still wins', () => {
  const aion = { name: 'AION2x', hwnd: 5, path: AION, title: 'AION2', pid: 5 }
  assert.equal(findGameWindow([aion]).game, 'AION2')
  assert.equal(findGameWindow([aion, wowWindow]).game, 'World of Warcraft')
  assert.equal(currentGame([aion], ['explorer.exe']), 'AION2')
})
