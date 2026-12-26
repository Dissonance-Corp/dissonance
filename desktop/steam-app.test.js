'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { steamLibraryOf, parseAppManifest, steamAppIdOf } = require('./steam-app')

const AION_MANIFEST = `"AppState"
{
\t"appid"\t\t"3393110"
\t"Universe"\t\t"1"
\t"name"\t\t"AION 2"
\t"installdir"\t\t"AION2"
}`

test('steamLibraryOf splits the library folder and the game folder, on any drive or separator', () => {
  assert.deepEqual(steamLibraryOf('C:\\Program Files (x86)\\Steam\\steamapps\\common\\AION2\\Aion2\\Binaries\\Win64\\AION2.exe'), {
    steamapps: 'C:\\Program Files (x86)\\Steam\\steamapps',
    installdir: 'AION2',
  })
  assert.deepEqual(steamLibraryOf('/home/p/.steam/steam/SteamApps/common/Factorio/bin/x64/factorio'), {
    steamapps: '/home/p/.steam/steam/SteamApps',
    installdir: 'Factorio',
  })
  assert.equal(steamLibraryOf('C:\\Games\\_forever_\\Wow.exe'), null)
  assert.equal(steamLibraryOf(null), null)
})

test('parseAppManifest reads the app id and its folder', () => {
  assert.deepEqual(parseAppManifest(AION_MANIFEST), { appid: 3393110, installdir: 'AION2' })
  assert.equal(parseAppManifest('"AppState" { "name" "x" }'), null)
  assert.equal(parseAppManifest(undefined), null)
})

test('steamAppIdOf finds the manifest whose folder is the game\'s', async () => {
  const lib = fs.mkdtempSync(path.join(os.tmpdir(), 'steamapps-'))
  const steamapps = path.join(lib, 'steamapps')
  fs.mkdirSync(steamapps)
  fs.writeFileSync(path.join(steamapps, 'appmanifest_570.acf'), '"AppState" { "appid" "570" "installdir" "dota 2 beta" }')
  fs.writeFileSync(path.join(steamapps, 'appmanifest_3393110.acf'), AION_MANIFEST)
  fs.writeFileSync(path.join(steamapps, 'libraryfolders.vdf'), 'not a manifest')

  const exe = path.join(steamapps, 'common', 'aion2', 'Aion2', 'Binaries', 'Win64', 'AION2.exe')
  assert.equal(await steamAppIdOf(exe), 3393110)
  // Not installed in this library: no id.
  assert.equal(await steamAppIdOf(path.join(steamapps, 'common', 'Valheim', 'valheim.exe')), null)
  // Outside Steam, or a library that is gone.
  assert.equal(await steamAppIdOf('C:\\Games\\_forever_\\Wow.exe'), null)
  assert.equal(await steamAppIdOf(path.join(lib, 'gone', 'steamapps', 'common', 'X', 'x.exe')), null)
})
