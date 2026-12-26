#!/usr/bin/env node
// Writes src/theme/themes.css from the shared design tokens in design/themes/*.json,
// so the web and the native app read the same colors.
//
//   node scripts/gen-theme-css.mjs          write the file
//   node scripts/gen-theme-css.mjs --check  exit 1 if the file is out of date (used by a test)
//
// Every token becomes a Tailwind color: "bg-surface" → --color-bg-surface → `bg-bg-surface`,
// `border-bg-surface`, `text-bg-surface`…; "text-muted" → `text-text-muted`. Dark is the
// default; other themes only list what differs, under [data-theme="<id>"]. Elements inside
// [data-fixed-dark] (the landing page) keep the dark values whatever the theme.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const themesDir = path.resolve(here, '../../design/themes')
const outFile = path.resolve(here, '../src/theme/themes.css')
const listFile = path.resolve(here, '../src/theme/themeList.ts')
/** The picker's order: dark ones, light ones, then high contrast; a theme not listed goes last. */
const ORDER = ['dark', 'amoled', 'ocean', 'forest', 'plum', 'ember', 'pixel', 'fortress', 'frost', 'light', 'sand', 'parchment', 'lavender', 'high-contrast']

function loadThemes() {
  const themes = new Map()
  for (const name of fs.readdirSync(themesDir).sort()) {
    if (!name.endsWith('.json')) continue
    const theme = JSON.parse(fs.readFileSync(path.join(themesDir, name), 'utf8'))
    themes.set(theme.id, theme)
  }
  return themes
}

/** Colors of `id` with its `extends` chain applied (same rule as the native app). */
function resolve(themes, id) {
  const chain = []
  for (let t = themes.get(id); t && !chain.includes(t); t = themes.get(t.extends)) chain.push(t)
  return Object.assign({}, ...chain.reverse().map((t) => t.colors ?? {}))
}

function block(selector, colors, indent = '') {
  const width = Math.max(...Object.keys(colors).map((k) => k.length))
  const lines = Object.entries(colors).map(
    ([k, v]) => `${indent}  --color-${k}:${' '.repeat(width - k.length + 1)}${v.toUpperCase()};`,
  )
  return `${indent}${selector} {\n${lines.join('\n')}\n${indent}}`
}

/** Base (`dark`/`light`) of `id`, through its `extends` chain. */
function baseOf(themes, id) {
  for (let t = themes.get(id), seen = 0; t && seen < 10; t = themes.get(t.extends), seen++) if (t.base) return t.base
  return 'dark'
}

/** src/theme/themeList.ts: every theme, its base and the colors of its picker swatch. */
export function buildThemeList() {
  const themes = loadThemes()
  const ids = [...ORDER.filter((id) => themes.has(id)), ...[...themes.keys()].filter((id) => !ORDER.includes(id)).sort()]
  const rows = ids.map((id) => {
    const c = resolve(themes, id)
    const swatch = { rail: c['bg-rail'], bg: c['bg-primary'], fg: c['text-normal'], muted: c['text-muted'], accent: c.accent }
    const fields = Object.entries(swatch).map(([k, v]) => `${k}: '${v}'`).join(', ')
    const all = Object.entries(c).map(([k, v]) => `'${k}': '${v.toUpperCase()}'`).join(', ')
    const radius = themes.get(id)?.radius ?? 8
    const style = themes.get(id)?.style ?? 'default'
    return `  {\n    id: '${id}',\n    base: '${baseOf(themes, id)}',\n    radius: ${radius},\n    style: '${style}',\n    swatch: { ${fields} },\n    colors: { ${all} },\n  },`
  })
  return [
    '// Generated from design/themes/*.json by scripts/gen-theme-css.mjs. Do not edit.',
    '',
    "export type ThemeBase = 'dark' | 'light'",
    '',
    'export interface ThemeInfo {',
    '  id: string',
    '  base: ThemeBase',
    '  /** Corner radius in px (the default is 8). */',
    '  radius: number',
    '  /** How it is drawn besides its colors: `pixel` (bevels, stars, a landscape), `fantasy` (gold frames, metal keys, painted backgrounds) `frost` (ice, iron and stone) or `parchment` (aged paper, leather and gold). */',
    "  style: 'default' | 'pixel' | 'fantasy' | 'frost' | 'parchment'",
    '  /** The picker\'s little window: rail, background, text, faded text, accent. */',
    '  swatch: { rail: string; bg: string; fg: string; muted: string; accent: string }',
    '  /** Every token: where a theme of your own can start from. */',
    '  colors: Record<string, string>',
    '}',
    '',
    'export const THEME_LIST: ThemeInfo[] = [',
    ...rows,
    ']',
    '',
  ].join('\n')
}

export function buildThemeCss() {
  const themes = loadThemes()
  const dark = resolve(themes, 'dark')
  const parts = [
    '/* Generated from design/themes/*.json by scripts/gen-theme-css.mjs. Do not edit:',
    '   change the JSON and run `node scripts/gen-theme-css.mjs`. */',
    '',
    '/* Dark is the default. `static` keeps every variable in the output, used or not. */',
    block('@theme static', dark),
    '',
    '@layer base {',
  ]
  for (const id of [...themes.keys()].filter((id) => id !== 'dark')) {
    const colors = resolve(themes, id)
    const diff = Object.fromEntries(Object.entries(colors).filter(([k, v]) => dark[k]?.toUpperCase() !== v.toUpperCase()))
    if (Object.keys(diff).length) parts.push(block(`[data-theme="${id}"]`, diff, '  '), '')
  }
  parts.push(block('[data-fixed-dark]', dark, '  '), '}', '')
  return parts.join('\n')
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const css = buildThemeCss()
  const list = buildThemeList()
  if (process.argv.includes('--check')) {
    for (const [file, want] of [[outFile, css], [listFile, list]]) {
      const current = fs.existsSync(file) ? fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n') : ''
      if (current !== want) {
        console.error(`${path.basename(file)} is out of date: run \`node scripts/gen-theme-css.mjs\``)
        process.exit(1)
      }
    }
  } else {
    fs.mkdirSync(path.dirname(outFile), { recursive: true })
    fs.writeFileSync(outFile, css)
    fs.writeFileSync(listFile, list)
    console.log(`wrote ${path.relative(process.cwd(), outFile)} and ${path.relative(process.cwd(), listFile)}`)
  }
}
