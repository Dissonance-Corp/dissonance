'use strict'

// Reads the character the Dissonance addon saved (SavedVariables/Dissonance.lua). No Electron
// imports, so this is unit-testable. The file is plain data written by the game; it is read
// with a tiny parser (never evaluated) and every field is checked before it leaves here.
const fs = require('node:fs')
const path = require('node:path')

const SAVED_FILE = 'Dissonance.lua'
const MAX_FILE_BYTES = 1024 * 1024
const MAX_TEXT = 60

// Class tokens of the game (language independent). The page picks the icon from this.
const CLASS_FILES = new Set([
  'WARRIOR',
  'PALADIN',
  'HUNTER',
  'ROGUE',
  'PRIEST',
  'SHAMAN',
  'MAGE',
  'WARLOCK',
  'DRUID',
  'DEATHKNIGHT',
  'MONK',
  'DEMONHUNTER',
  'EVOKER',
])

const ESCAPES = { n: '\n', t: '\t', r: '\r', a: '\x07', b: '\b', f: '\f', v: '\v', '\\': '\\', '"': '"', "'": "'" }

/**
 * Parses the Lua literal that SavedVariables files hold: `Name = { ... }` assignments with
 * tables, strings, numbers and booleans. Returns { Name: value }. Throws on anything else.
 */
function parseLua(text) {
  const src = String(text).replace(/^\uFEFF/, '')
  let i = 0

  const fail = (what) => {
    throw new Error(`lua parse: ${what} at ${i}`)
  }

  function skip() {
    for (;;) {
      while (i < src.length && /\s/.test(src[i])) i++
      if (src.startsWith('--', i)) {
        const long = /^--\[(=*)\[/.exec(src.slice(i, i + 40))
        if (long) {
          const end = src.indexOf(`]${long[1]}]`, i)
          i = end < 0 ? src.length : end + long[1].length + 2
        } else {
          while (i < src.length && src[i] !== '\n') i++
        }
      } else return
    }
  }

  function readString() {
    const quote = src[i++]
    let out = ''
    while (i < src.length && src[i] !== quote) {
      const ch = src[i++]
      if (ch !== '\\') {
        out += ch
        continue
      }
      const next = src[i++]
      if (next in ESCAPES) out += ESCAPES[next]
      else if (/[0-9]/.test(next)) {
        let digits = next
        while (digits.length < 3 && /[0-9]/.test(src[i] || '')) digits += src[i++]
        out += String.fromCharCode(Number(digits))
      } else if (next === '\n') out += '\n'
      else fail('bad escape')
    }
    if (src[i] !== quote) fail('unterminated string')
    i++
    return out
  }

  function readValue() {
    skip()
    const ch = src[i]
    if (ch === '{') return readTable()
    if (ch === '"' || ch === "'") return readString()
    const num = /^-?(?:0[xX][0-9a-fA-F]+|\d+\.?\d*(?:[eE][+-]?\d+)?|\.\d+(?:[eE][+-]?\d+)?)/.exec(src.slice(i, i + 40))
    if (num) {
      i += num[0].length
      return Number(num[0])
    }
    const word = /^[A-Za-z_]\w*/.exec(src.slice(i, i + 10))
    if (word && ['true', 'false', 'nil'].includes(word[0])) {
      i += word[0].length
      return word[0] === 'true' ? true : word[0] === 'false' ? false : null
    }
    return fail('unexpected value')
  }

  function readTable() {
    i++ // {
    const table = Object.create(null)
    let position = 1
    for (;;) {
      skip()
      if (src[i] === '}') {
        i++
        return table
      }
      if (i >= src.length) fail('unterminated table')

      let key
      if (src[i] === '[') {
        i++
        key = readValue()
        skip()
        if (src[i++] !== ']') fail('expected ]')
        skip()
        if (src[i++] !== '=') fail('expected =')
        table[key] = readValue()
      } else {
        const name = /^([A-Za-z_]\w*)\s*=(?!=)/.exec(src.slice(i, i + 80))
        if (name) {
          i += name[0].length
          table[name[1]] = readValue()
        } else {
          table[position++] = readValue()
        }
      }
      skip()
      if (src[i] === ',' || src[i] === ';') i++
    }
  }

  const result = Object.create(null)
  for (;;) {
    skip()
    if (i >= src.length) return result
    const name = /^([A-Za-z_]\w*)\s*=(?!=)/.exec(src.slice(i, i + 80))
    if (!name) fail('expected an assignment')
    i += name[0].length
    result[name[1]] = readValue()
  }
}

function text(value, max = MAX_TEXT) {
  if (typeof value !== 'string') return ''
  // eslint-disable-next-line no-control-regex
  return value.replace(/[\u0000-\u001f\u007f]/g, '').trim().slice(0, max)
}

/** A character record from the file, reduced to fields the page may show; null when unusable. */
function sanitizeCharacter(raw) {
  if (!raw || typeof raw !== 'object') return null
  const name = text(raw.name, 24)
  const level = Math.trunc(Number(raw.level))
  const classFile = typeof raw.classFile === 'string' ? raw.classFile.toUpperCase() : ''
  if (!name || !Number.isFinite(level) || level < 1 || level > 200 || !CLASS_FILES.has(classFile)) return null
  const raceFile = typeof raw.raceFile === 'string' && /^[A-Za-z]{1,24}$/.test(raw.raceFile) ? raw.raceFile : ''
  const at = Math.trunc(Number(raw.at))
  return {
    name,
    realm: text(raw.realm),
    race: text(raw.race),
    raceFile,
    class: text(raw.class),
    classFile,
    level,
    faction: text(raw.faction, 20),
    zone: text(raw.zone),
    subzone: text(raw.subzone),
    at: Number.isFinite(at) && at > 0 ? at : 0,
  }
}

/** The character the file says was played last, or null. */
function characterFromSavedVariables(source) {
  let db
  try {
    db = parseLua(source).DissonanceDB
  } catch {
    return null
  }
  if (!db || typeof db !== 'object' || !db.characters || typeof db.characters !== 'object') return null
  const last = typeof db.last === 'string' ? sanitizeCharacter(db.characters[db.last]) : null
  if (last) return last
  // No (valid) "last": fall back to the most recently saved character.
  let best = null
  for (const raw of Object.values(db.characters)) {
    const character = sanitizeCharacter(raw)
    if (character && (!best || character.at > best.at)) best = character
  }
  return best
}

/** Every valid character the file holds (the addon keeps one per name + realm). */
function allCharactersFromSavedVariables(source) {
  let db
  try {
    db = parseLua(source).DissonanceDB
  } catch {
    return []
  }
  if (!db || typeof db !== 'object' || !db.characters || typeof db.characters !== 'object') return []
  return Object.values(db.characters)
    .map(sanitizeCharacter)
    .filter(Boolean)
}

/** Every account's Dissonance.lua under `<flavorDir>/WTF/Account/<id>/SavedVariables`. */
function savedVariableFiles(flavorDir) {
  const accounts = path.join(flavorDir, 'WTF', 'Account')
  let names
  try {
    names = fs.readdirSync(accounts)
  } catch {
    return []
  }
  const files = []
  for (const name of names) {
    const file = path.join(accounts, name, 'SavedVariables', SAVED_FILE)
    try {
      const stat = fs.statSync(file)
      if (stat.isFile() && stat.size <= MAX_FILE_BYTES) files.push({ file, mtimeMs: stat.mtimeMs, size: stat.size })
    } catch {
      // this account never ran the addon
    }
  }
  return files
}

/**
 * Reads the character when the game folder is known. The file is only parsed again when it
 * changed on disk (the game rewrites it at /reload and logout). Besides the character played
 * last, `others` lists the player's other saved characters, so the profile can show them all.
 */
function createCharacterReader({ getFlavorDir, readFile = (file) => fs.readFileSync(file, 'utf8'), listFiles = savedVariableFiles }) {
  const cache = new Map() // file -> { key, character, all }

  return function read() {
    const dir = getFlavorDir()
    if (!dir) return null
    let best = null
    const everyone = []
    for (const { file, mtimeMs, size } of listFiles(dir)) {
      const key = `${mtimeMs}:${size}`
      let entry = cache.get(file)
      if (!entry || entry.key !== key) {
        let character = null
        let all = []
        try {
          const source = readFile(file)
          character = characterFromSavedVariables(source)
          all = allCharactersFromSavedVariables(source)
        } catch {
          // unreadable right now (the game may be writing it): try again next time
        }
        entry = { key, character, all }
        cache.set(file, entry)
      }
      if (entry.character && (!best || entry.character.at > best.at)) best = entry.character
      everyone.push(...entry.all)
    }
    if (!best) return null
    const same = (a, b) => a.name === b.name && a.realm === b.realm
    const others = everyone.filter((c) => !same(c, best))
    return others.length > 0 ? { ...best, others } : best
  }
}

module.exports = {
  CLASS_FILES,
  parseLua,
  sanitizeCharacter,
  characterFromSavedVariables,
  allCharactersFromSavedVariables,
  savedVariableFiles,
  createCharacterReader,
}
