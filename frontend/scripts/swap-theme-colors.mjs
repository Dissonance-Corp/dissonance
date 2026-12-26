#!/usr/bin/env node
// Replaces hard-coded hex classes with theme token classes, using src/theme/colorMap.ts:
// `bg-[#2B2D33]/60` → `bg-bg-surface/60`, `hover:text-[#858B98]` → `hover:text-text-muted`.
// Then deletes the index.css patch rules whose class no longer appears anywhere in src.
//
//   node scripts/swap-theme-colors.mjs [--legacy] [--dry] <file or folder>...
//
// --legacy  also swaps the Discord-era colors (LEGACY in colorMap.ts: a small visual change)
// --dry     only prints what would change
//
// It also lists swaps that change the light or AMOLED theme: classes the patch layer never
// covered, so they showed the dark color there and now follow the theme. Dark never changes
// for EXACT colors. Needs Node 23.6+ (imports the TypeScript map directly).
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { tokenFor } from '../src/theme/colorMap.ts'

const here = path.dirname(fileURLToPath(import.meta.url))
const frontend = path.resolve(here, '..')
const src = path.join(frontend, 'src')
const indexCss = path.join(src, 'index.css')
const args = process.argv.slice(2)
const legacy = args.includes('--legacy')
const dry = args.includes('--dry')
const targets = args.filter((a) => !a.startsWith('--')).map((a) => path.resolve(a))
if (!targets.length) {
  console.error('usage: swap-theme-colors.mjs [--legacy] [--dry] <file or folder>...')
  process.exit(2)
}

// Token values per theme, to tell which swaps the patch layer did not cover.
const themesDir = path.resolve(frontend, '../design/themes')
const themes = new Map(
  fs.readdirSync(themesDir).filter((n) => n.endsWith('.json'))
    .map((n) => JSON.parse(fs.readFileSync(path.join(themesDir, n), 'utf8')))
    .map((t) => [t.id, t]),
)
const resolve = (id) => {
  const chain = []
  for (let t = themes.get(id); t && !chain.includes(t); t = themes.get(t.extends)) chain.push(t)
  return Object.assign({}, ...chain.reverse().map((t) => t.colors ?? {}))
}
const values = { dark: resolve('dark'), light: resolve('light'), amoled: resolve('amoled') }

const UTIL = 'bg|text|border(?:-[trblxy])?|divide|ring-offset|ring|outline|fill|stroke|placeholder|from|via|to|accent|caret|decoration'
// variants (hover:, md:, [&>td]:, data-[state=open]:…) + utility + [#hex] + optional /opacity
const CLASS = new RegExp(`((?:[\\w&>=\\[\\]/.-]*?:)*)(${UTIL})-\\[#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})\\](\\/\\d+)?(?![\\w-])`, 'g')

const files = []
const walk = (p) => {
  if (fs.statSync(p).isDirectory()) for (const n of fs.readdirSync(p)) walk(path.join(p, n))
  // Tests too: they assert the same class names.
  else if (/\.tsx?$/.test(p) && !p.startsWith(path.join(src, 'theme'))) files.push(p)
}
targets.forEach(walk)

const css = fs.readFileSync(indexCss, 'utf8')
const patched = (theme, cls) => {
  const plain = css.split('\n').filter((l) => l.includes(`data-theme="${theme}"`)).map((l) => l.replaceAll('\\', ''))
  return plain.some((l) => {
    const i = l.indexOf(`.${cls}`)
    return i >= 0 && !/[\w\-\]/]/.test(l[i + cls.length + 1] ?? '')
  })
}

let total = 0
const themeChanges = new Map()
for (const file of files) {
  const before = fs.readFileSync(file, 'utf8')
  let n = 0
  const after = before.replace(CLASS, (all, variants, util, hex, opacity = '') => {
    let h = hex.toUpperCase()
    if (h.length === 3) h = [...h].map((c) => c + c).join('')
    const base = util.startsWith('border') || util === 'divide' ? 'border' : util
    const token = tokenFor(`#${h}`, base, { legacy })
    if (!token) return all
    n++
    for (const theme of ['light', 'amoled']) {
      if (values[theme][token]?.toUpperCase() !== values.dark[token]?.toUpperCase() && !patched(theme, all)) {
        const key = `${theme}: ${all} → ${variants}${util}-${token}${opacity}`
        themeChanges.set(key, [...(themeChanges.get(key) ?? []), path.relative(frontend, file)])
      }
    }
    return `${variants}${util}-${token}${opacity}`
  })
  if (n) {
    total += n
    console.log(`${String(n).padStart(4)}  ${path.relative(frontend, file)}`)
    if (!dry) fs.writeFileSync(file, after)
  }
}
console.log(`${total} classes swapped${dry ? ' (dry run)' : ''}`)

if (themeChanges.size) {
  console.log('\nChanges light/AMOLED (the patch layer had no rule for these):')
  for (const [k, where] of themeChanges) console.log(`  ${k}  (${[...new Set(where)].join(', ')})`)
}

// Patch rules whose class no longer appears in src.
const sources = []
const all = (p) => {
  if (fs.statSync(p).isDirectory()) for (const n of fs.readdirSync(p)) all(path.join(p, n))
  // src/theme only names hex classes in comments and tests; that is not a use.
  else if (/\.tsx?$/.test(p) && !p.startsWith(path.join(src, 'theme'))) sources.push(dry && files.includes(p) ? null : fs.readFileSync(p, 'utf8'))
}
all(src)
if (dry) {
  console.log('\n(dry run: index.css untouched)')
  process.exit(0)
}
const code = sources.join('\n')
const kept = []
const removed = []
for (const line of css.split('\n')) {
  const m = line.match(/^(?:@media [^{]+\{ )?\[data-theme="(?:light|amoled)"\] [^{]*?\.((?:[^\s.{,]|\\.)+?\\\[\\#[0-9a-fA-F]{6}\\\](?:\\\/\d+)?)/)
  // Only whole one-line rules: not a selector inside a list (ends with ","), nor the last
  // selector of a list, which carries the declarations of the whole list.
  const inList = line.trim().endsWith(',') || (kept.at(-1) ?? '').trim().endsWith(',')
  if (m && !inList) {
    const cls = m[1].replaceAll('\\', '')
    if (!code.includes(cls)) {
      removed.push(cls)
      continue
    }
  }
  kept.push(line)
}
if (removed.length) {
  fs.writeFileSync(indexCss, kept.join('\n'))
  console.log(`\nindex.css: removed ${removed.length} patch rules no longer used`)
}
