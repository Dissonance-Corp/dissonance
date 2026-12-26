'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const {
  parseLua,
  sanitizeCharacter,
  characterFromSavedVariables,
  allCharactersFromSavedVariables,
  createCharacterReader,
} = require('./wow-character')

// What the game writes (tabs, ["key"] = value, trailing commas, numbered comments).
const SAMPLE = `
DissonanceDB = {
\t["characters"] = {
\t\t["Aa-CAMWOW US1 Realm 7 PvE"] = {
\t\t\t["raceFile"] = "Scourge",
\t\t\t["subzone"] = "",
\t\t\t["level"] = 1,
\t\t\t["race"] = "Morto-vivo",
\t\t\t["v"] = 1,
\t\t\t["faction"] = "Horde",
\t\t\t["zone"] = "Clareiras de Tirisfal",
\t\t\t["realm"] = "CAMWOW US1 Realm 7 PvE",
\t\t\t["class"] = "Bruxo",
\t\t\t["at"] = 1762000000,
\t\t\t["classFile"] = "WARLOCK",
\t\t\t["name"] = "Aa",
\t\t},
\t},
\t["last"] = "Aa-CAMWOW US1 Realm 7 PvE",
}
`

test('parseLua reads the SavedVariables layout', () => {
  const db = parseLua(SAMPLE).DissonanceDB
  assert.equal(db.last, 'Aa-CAMWOW US1 Realm 7 PvE')
  assert.equal(db.characters['Aa-CAMWOW US1 Realm 7 PvE'].level, 1)
  assert.equal(db.characters['Aa-CAMWOW US1 Realm 7 PvE'].class, 'Bruxo')
})

test('parseLua handles escapes, comments, arrays, booleans, nil and negative numbers', () => {
  const out = parseLua(`
    -- a comment
    A = { "x", "y", -- [2]
      3 }
    --[[ block
    comment ]]
    B = "he said \\"hi\\"\\n\\195\\161"
    C = { ["on"] = true, off = false, none = nil, n = -1.5, h = 0x10 }
  `)
  assert.deepEqual({ ...out.A }, { 1: 'x', 2: 'y', 3: 3 })
  assert.equal(out.B, 'he said "hi"\n\xc3\xa1')
  assert.equal(out.C.on, true)
  assert.equal(out.C.off, false)
  assert.equal(out.C.none, null)
  assert.equal(out.C.n, -1.5)
  assert.equal(out.C.h, 16)
})

test('parseLua rejects code instead of running it', () => {
  assert.throws(() => parseLua('A = os.execute("calc")'))
  assert.throws(() => parseLua('A = { 1, 2'))
  assert.throws(() => parseLua('A = "open'))
  assert.throws(() => parseLua('print("x")'))
})

test('parseLua keeps __proto__ as plain data', () => {
  const out = parseLua('A = { ["__proto__"] = { polluted = true } }')
  assert.equal(({}).polluted, undefined)
  assert.equal(out.A.__proto__.polluted, true)
})

test('characterFromSavedVariables returns the last character, cleaned', () => {
  assert.deepEqual(characterFromSavedVariables(SAMPLE), {
    name: 'Aa',
    realm: 'CAMWOW US1 Realm 7 PvE',
    race: 'Morto-vivo',
    raceFile: 'Scourge',
    class: 'Bruxo',
    classFile: 'WARLOCK',
    level: 1,
    faction: 'Horde',
    zone: 'Clareiras de Tirisfal',
    subzone: '',
    at: 1762000000,
  })
})

test('without a valid "last" it falls back to the newest character', () => {
  const src = `DissonanceDB = { characters = {
    a = { name = "Old", classFile = "MAGE", level = 5, at = 10 },
    b = { name = "New", classFile = "ROGUE", level = 7, at = 20 },
    c = { name = "Bad", classFile = "NOPE", level = 9, at = 30 },
  }, last = "gone" }`
  assert.equal(characterFromSavedVariables(src).name, 'New')
})

test('garbage or an empty file gives null', () => {
  assert.equal(characterFromSavedVariables(''), null)
  assert.equal(characterFromSavedVariables('DissonanceDB = {'), null)
  assert.equal(characterFromSavedVariables('DissonanceDB = {}'), null)
  assert.equal(characterFromSavedVariables('Other = 1'), null)
})

test('sanitizeCharacter checks every field', () => {
  const ok = { name: 'Aa', classFile: 'mage', level: 10, at: 5 }
  assert.equal(sanitizeCharacter(ok).classFile, 'MAGE')
  assert.equal(sanitizeCharacter({ ...ok, level: 0 }), null)
  assert.equal(sanitizeCharacter({ ...ok, level: 'x' }), null)
  assert.equal(sanitizeCharacter({ ...ok, level: 999 }), null)
  assert.equal(sanitizeCharacter({ ...ok, name: '' }), null)
  assert.equal(sanitizeCharacter({ ...ok, classFile: 'HACKER' }), null)
  assert.equal(sanitizeCharacter(null), null)
  assert.equal(sanitizeCharacter('x'), null)

  const noisy = sanitizeCharacter({ ...ok, zone: `Zone\u0000\n${'x'.repeat(200)}`, raceFile: '<img>', level: 12.9 })
  assert.equal(noisy.zone.length, 60)
  assert.ok(!/[\u0000-\u001f]/.test(noisy.zone))
  assert.equal(noisy.raceFile, '')
  assert.equal(noisy.level, 12)
})

test('the reader parses again only when the file changed, and picks the newest account', () => {
  let reads = 0
  const files = [
    { file: 'a', mtimeMs: 1, size: 1 },
    { file: 'b', mtimeMs: 1, size: 1 },
  ]
  const contents = {
    a: 'DissonanceDB = { characters = { x = { name = "A", classFile = "MAGE", level = 3, at = 1 } }, last = "x" }',
    b: 'DissonanceDB = { characters = { y = { name = "B", classFile = "ROGUE", level = 4, at = 2 } }, last = "y" }',
  }
  const read = createCharacterReader({
    getFlavorDir: () => 'dir',
    listFiles: () => files,
    readFile: (file) => {
      reads++
      return contents[file]
    },
  })
  assert.equal(read().name, 'B')
  assert.equal(read().name, 'B')
  assert.equal(reads, 2)

  files[0] = { file: 'a', mtimeMs: 2, size: 2 }
  contents.a = 'DissonanceDB = { characters = { x = { name = "A", classFile = "MAGE", level = 3, at = 9 } }, last = "x" }'
  assert.equal(read().name, 'A')
  assert.equal(reads, 3)
})

test('the reader sends the other saved characters along with the last one', () => {
  const src = `DissonanceDB = { characters = {
    a = { name = "Fragoso", realm = "R", classFile = "PALADIN", level = 30, at = 20 },
    b = { name = "Outro", realm = "R", classFile = "MAGE", level = 12, at = 10 },
    c = { name = "Ruim", realm = "R", classFile = "NOPE", level = 9, at = 30 },
  }, last = "a" }`
  const read = createCharacterReader({
    getFlavorDir: () => 'dir',
    listFiles: () => [{ file: 'a', mtimeMs: 1, size: 1 }],
    readFile: () => src,
  })
  const result = read()
  assert.equal(result.name, 'Fragoso')
  assert.deepEqual(
    result.others.map((c) => c.name),
    ['Outro'],
  )
  assert.equal(allCharactersFromSavedVariables(src).length, 2)
  assert.deepEqual(allCharactersFromSavedVariables('DissonanceDB = {'), [])

  // A single character has nothing to add.
  const single = createCharacterReader({
    getFlavorDir: () => 'dir',
    listFiles: () => [{ file: 'a', mtimeMs: 1, size: 1 }],
    readFile: () => 'DissonanceDB = { characters = { x = { name = "A", classFile = "MAGE", level = 3, at = 1 } }, last = "x" }',
  })()
  assert.equal(single.others, undefined)
})

test('the reader gives null without a game folder and survives read errors', () => {
  assert.equal(createCharacterReader({ getFlavorDir: () => null })(), null)
  const read = createCharacterReader({
    getFlavorDir: () => 'dir',
    listFiles: () => [{ file: 'a', mtimeMs: 1, size: 1 }],
    readFile: () => {
      throw new Error('busy')
    },
  })
  assert.equal(read(), null)
})
