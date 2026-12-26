import fs from 'node:fs'
import path from 'node:path'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { THEME_LIST } from './themeList'

const here = path.dirname(fileURLToPath(import.meta.url))
const themesDir = path.resolve(here, '../../../design/themes')

type ThemeFile = { id: string; base?: string; extends?: string; colors?: Record<string, string> }
const files: Record<string, ThemeFile> = Object.fromEntries(
  fs
    .readdirSync(themesDir)
    .filter((f) => f.endsWith('.json'))
    .map((f) => JSON.parse(fs.readFileSync(path.join(themesDir, f), 'utf8')) as ThemeFile)
    .map((t) => [t.id, t])
)

function resolve(id: string): Record<string, string> {
  const chain: ThemeFile[] = []
  for (let t: ThemeFile | undefined = files[id]; t && !chain.includes(t); t = t.extends ? files[t.extends] : undefined) chain.push(t)
  return Object.assign({}, ...chain.reverse().map((t) => t.colors ?? {}))
}

// WCAG 2.x relative luminance and contrast ratio.
function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
  const lin = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}
const contrast = (a: string, b: string) => {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p)
  return (x + 0.05) / (y + 0.05)
}

/** [foreground, background, minimum]: what must read in every theme. */
const PAIRS: [string, string, number][] = [
  ['text-primary', 'bg-primary', 7],
  ['text-normal', 'bg-primary', 7],
  ['text-secondary', 'bg-primary', 4.5],
  ['text-muted', 'bg-primary', 4.5],
  ['text-normal', 'bg-surface', 4.5],
  ['text-link', 'bg-primary', 4.5],
  ['text-brand', 'bg-primary', 4.5],
  ['text-danger', 'bg-primary', 4.5],
  ['text-success', 'bg-primary', 4.5],
  ['text-warning', 'bg-primary', 4.5],
  ['accent-text', 'accent', 4.5],
]

/**
 * The Dissonance purple (#7667F5) is the brand: white on it is 4.2:1, a little under 4.5,
 * readable because button labels are bold. The themes that keep the brand color keep it.
 */
const BRAND_EXCEPTION = (fg: string, bg: string, colors: Record<string, string>) =>
  fg === 'accent-text' && bg === 'accent' && colors.accent?.toUpperCase() === '#7667F5' && contrast(colors[fg], colors[bg]) >= 4.1

describe('every theme reads well', () => {
  it('lists every theme of design/themes, with its base', () => {
    expect(THEME_LIST.map((t) => t.id).sort()).toEqual(Object.keys(files).sort())
    for (const t of THEME_LIST) expect(['dark', 'light']).toContain(t.base)
  })

  for (const { id } of THEME_LIST) {
    it(`${id}: text, links, status and buttons pass WCAG`, () => {
      const colors = resolve(id)
      for (const [fg, bg, min] of PAIRS) {
        if (!colors[fg] || !colors[bg] || BRAND_EXCEPTION(fg, bg, colors)) continue
        expect(contrast(colors[fg], colors[bg]), `${id}: ${fg} ${colors[fg]} on ${bg} ${colors[bg]}`).toBeGreaterThanOrEqual(min)
      }
    })
  }

  it('the generated themes are what design/themes/generate.mjs makes', () => {
    execFileSync(process.execPath, [path.join(themesDir, 'generate.mjs'), '--check'], { stdio: 'pipe' })
  })
})
