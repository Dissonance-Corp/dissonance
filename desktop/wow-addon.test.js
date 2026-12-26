'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const {
  flavorDirOf,
  parseTocVersion,
  compareVersions,
  inspectAddon,
  installAddon,
  addonFolder,
  candidateFlavorDirs,
  findInstalledFlavorDirs,
} = require('./wow-addon')
const { createWowAddonWatcher } = require('./wow-addon-watch')

const FOREVER_EXE = 'C:\\Program Files (x86)\\World of Warcraft\\_forever_\\Wow.exe'
// A game folder that exists on no machine: tests that run the watcher must never reach a real install.
const MISSING_FOREVER_DIR = 'Q:\\dissonance-test-no-such-drive\\World of Warcraft\\_forever_'

function tmp() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'dissonance-wow-'))
}

/** A fake bundled addon and a fake game folder with an Interface directory. */
function setup({ bundled = '0.2.0', installed = null, withInterface = true } = {}) {
  const root = tmp()
  const source = path.join(root, 'bundle')
  const game = path.join(root, '_forever_')
  fs.mkdirSync(source, { recursive: true })
  fs.writeFileSync(path.join(source, 'Dissonance.toc'), `## Interface: 16001\n## Version: ${bundled}\n\nDissonance.lua\n`)
  fs.writeFileSync(path.join(source, 'Dissonance.lua'), '-- addon')
  fs.writeFileSync(path.join(source, 'notes.txt'), 'not an addon file')
  if (withInterface) fs.mkdirSync(path.join(game, 'Interface', 'AddOns'), { recursive: true })
  else fs.mkdirSync(game, { recursive: true })
  if (installed) {
    const dir = addonFolder(game)
    fs.mkdirSync(dir, { recursive: true })
    fs.writeFileSync(path.join(dir, 'Dissonance.toc'), `## Version: ${installed}\n`)
  }
  return { source, game }
}

test('flavorDirOf accepts only Wow.exe inside the _forever_ folder', () => {
  assert.equal(flavorDirOf(FOREVER_EXE), 'C:\\Program Files (x86)\\World of Warcraft\\_forever_')
  assert.equal(flavorDirOf(FOREVER_EXE.toLowerCase()), 'c:\\program files (x86)\\world of warcraft\\_forever_')
  assert.equal(flavorDirOf('C:\\Program Files (x86)\\World of Warcraft\\_retail_\\Wow.exe'), null)
  assert.equal(flavorDirOf('C:\\Program Files (x86)\\World of Warcraft\\_forever_\\BlizzardError.exe'), null)
  assert.equal(flavorDirOf('Wow.exe'), null)
  assert.equal(flavorDirOf(''), null)
  assert.equal(flavorDirOf(null), null)
})

test('parseTocVersion and compareVersions', () => {
  assert.equal(parseTocVersion('## Interface: 16001\n## Version: 0.2.0\n'), '0.2.0')
  assert.equal(parseTocVersion('## Title: x'), null)
  assert.ok(compareVersions('0.10.0', '0.9.0') > 0)
  assert.ok(compareVersions('0.2', '0.2.0') === 0)
  assert.ok(compareVersions('0.1.9', '0.2.0') < 0)
})

test('installs into a game without the addon, copying only .toc and .lua files', () => {
  const { source, game } = setup()
  assert.deepEqual(installAddon(source, game), { status: 'installed', version: '0.2.0' })
  assert.deepEqual(fs.readdirSync(addonFolder(game)).sort(), ['Dissonance.lua', 'Dissonance.toc'])
})

test('updates an older copy, leaves a current or newer one alone', () => {
  const old = setup({ installed: '0.1.0' })
  assert.deepEqual(installAddon(old.source, old.game), { status: 'updated', version: '0.2.0' })
  assert.equal(inspectAddon(old.source, old.game).installed, '0.2.0')

  const same = setup({ installed: '0.2.0' })
  assert.equal(installAddon(same.source, same.game).status, 'unchanged')

  const newer = setup({ installed: '0.9.0' })
  assert.equal(installAddon(newer.source, newer.game).status, 'unchanged')
  assert.equal(inspectAddon(newer.source, newer.game).installed, '0.9.0')
})

test('does nothing when the game has no Interface folder', () => {
  const { source, game } = setup({ withInterface: false })
  assert.equal(installAddon(source, game).status, 'unchanged')
  assert.equal(fs.existsSync(path.join(game, 'Interface')), false)
})

test('a missing bundle changes nothing, and a write failure is reported instead of thrown', () => {
  const { source, game } = setup()
  assert.equal(installAddon(path.join(game, 'missing'), game).status, 'unchanged')

  // The AddOns folder is a plain file, so creating Interface/AddOns/Dissonance fails.
  const blocked = setup()
  fs.rmSync(path.join(blocked.game, 'Interface', 'AddOns'), { recursive: true })
  fs.writeFileSync(path.join(blocked.game, 'Interface', 'AddOns'), 'x')
  const result = installAddon(blocked.source, blocked.game)
  assert.equal(result.status, 'error')
  assert.equal(typeof result.error, 'string')
  assert.ok(source)
})


test('candidateFlavorDirs lists the usual Battle.net places on each drive', () => {
  const dirs = candidateFlavorDirs(['C', 'D'])
  assert.ok(dirs.includes('C:\\Program Files (x86)\\World of Warcraft\\_forever_'))
  assert.ok(dirs.includes('D:\\World of Warcraft\\_forever_'))
  assert.ok(dirs.includes('D:\\Games\\World of Warcraft\\_forever_'))
  assert.ok(dirs.every((d) => d.endsWith('\\_forever_')))
})

test('findInstalledFlavorDirs only keeps folders that hold Wow.exe', () => {
  const real = 'C:\\Program Files (x86)\\World of Warcraft\\_forever_'
  const empty = 'D:\\World of Warcraft\\_forever_'
  const found = findInstalledFlavorDirs((p) => p === `${real}\\Wow.exe`, [real, empty])
  assert.deepEqual(found, [real])
  assert.deepEqual(findInstalledFlavorDirs(() => false, [real, empty]), [])
})

// --- the watcher: installs without asking

function watcher(over = {}) {
  const logs = []
  const installs = []
  const { source, game } = over.setup || setup()
  const w = createWowAddonWatcher({
    settings: { get: (k) => (k === 'wowAddonEnabled' ? over.enabled !== false : undefined) },
    findInstalled: over.findInstalled || (() => [game]),
    listWindows: async () => [],
    findGameWindow: over.findGameWindow || (() => null),
    sourceDir: source,
    log: (m) => logs.push(m),
    onInstalled: (r) => installs.push(r),
    setTimer: () => ({}),
    clearTimer: () => {},
  })
  return { w, game, source, logs, installs }
}

test('watcher installs the addon when the game is on disk, with no question and no running game', async () => {
  const { w, game, source, installs } = watcher()
  await w.tick()
  assert.equal(installs.length, 1)
  assert.equal(installs[0].status, 'installed')
  assert.equal(inspectAddon(source, game).installed, '0.2.0')
  assert.equal(w.getFlavorDir(), game)
})

test('watcher falls back to the running Wow.exe when the game is not in a usual place', async () => {
  const s = setup()
  const { w, installs } = watcher({
    setup: s,
    findInstalled: () => [],
    findGameWindow: () => ({ path: `${MISSING_FOREVER_DIR}\\Wow.exe` }),
  })
  await w.tick()
  // The exe path points at a folder that does not exist here: nothing to install into, no crash.
  assert.equal(installs.length, 0)
  assert.equal(w.getFlavorDir(), MISSING_FOREVER_DIR)
})

test('watcher updates an older copy and leaves a current one alone', async () => {
  const old = watcher({ setup: setup({ installed: '0.1.0' }) })
  await old.w.tick()
  assert.equal(old.installs[0].status, 'updated')

  const same = watcher({ setup: setup({ installed: '0.2.0' }) })
  await same.w.tick()
  assert.equal(same.installs.length, 0)
})

test('watcher does nothing when the setting is off, and recheck picks it up again', async () => {
  const state = { on: false }
  const s = setup()
  const installs = []
  const w = createWowAddonWatcher({
    settings: { get: () => state.on },
    findInstalled: () => [s.game],
    listWindows: async () => [],
    findGameWindow: () => null,
    sourceDir: s.source,
    onInstalled: (r) => installs.push(r),
    setTimer: () => ({}),
    clearTimer: () => {},
  })
  await w.tick()
  assert.equal(installs.length, 0)
  state.on = true
  w.recheck()
  await new Promise((r) => setImmediate(r))
  assert.equal(installs.length, 1)
})

test('watcher waits for the Interface folder and installs once it exists', async () => {
  const s = setup({ withInterface: false })
  const { w, installs } = watcher({ setup: s })
  await w.tick()
  assert.equal(installs.length, 0)
  fs.mkdirSync(path.join(s.game, 'Interface', 'AddOns'), { recursive: true })
  await w.tick()
  assert.equal(installs.length, 1)
})

test('watcher logs a failed install and tries again on the next check', async () => {
  const s = setup()
  fs.rmSync(path.join(s.game, 'Interface', 'AddOns'), { recursive: true })
  fs.writeFileSync(path.join(s.game, 'Interface', 'AddOns'), 'x')
  const { w, logs, installs } = watcher({ setup: s })
  await w.tick()
  assert.equal(installs.length, 0)
  assert.equal(logs.length, 1)
  fs.rmSync(path.join(s.game, 'Interface', 'AddOns'))
  fs.mkdirSync(path.join(s.game, 'Interface', 'AddOns'))
  await w.tick()
  assert.equal(installs.length, 1)
})

// --- the page's "Atualizar addon" button

test('status says the addon is outdated even with the option off, and update installs it now', async () => {
  const s = setup({ installed: '0.1.0' })
  const installs = []
  const w = createWowAddonWatcher({
    settings: { get: () => false },
    findInstalled: () => [s.game],
    listWindows: async () => [],
    findGameWindow: () => null,
    sourceDir: s.source,
    onInstalled: (r) => installs.push(r),
    setTimer: () => ({}),
    clearTimer: () => {},
  })
  assert.deepEqual(await w.status(), { outdated: true, installed: '0.1.0', bundled: '0.2.0' })

  const result = await w.update()
  assert.equal(result.status, 'updated')
  assert.equal(installs.length, 1)
  assert.equal(inspectAddon(s.source, s.game).installed, '0.2.0')
  assert.equal((await w.status()).outdated, false)
})

test('status and update leave a current, newer or missing addon alone', async () => {
  for (const installed of ['0.2.0', '0.9.0', null]) {
    const { w, game, source, installs } = watcher({ setup: setup({ installed }) })
    assert.equal((await w.status()).outdated, false)
    assert.equal((await w.update()).status, 'unchanged')
    assert.equal(installs.length, 0)
    assert.equal(inspectAddon(source, game).installed, installed)
  }
})

test('status is not outdated without a game folder', async () => {
  const none = watcher({ findInstalled: () => [] })
  assert.equal((await none.w.status()).outdated, false)
  assert.equal((await none.w.update()).status, 'unchanged')
})

test('a failed update is reported and logged, not thrown, and works once the problem is gone', async () => {
  const blocked = watcher({ setup: setup({ installed: '0.1.0' }) })
  const original = fs.writeFileSync
  fs.writeFileSync = () => {
    throw new Error('disk full')
  }
  try {
    const result = await blocked.w.update()
    assert.equal(result.status, 'error')
    assert.match(result.error, /disk full/)
    assert.equal(blocked.logs.length, 1)
  } finally {
    fs.writeFileSync = original
  }
  assert.equal((await blocked.w.update()).status, 'updated')
})
