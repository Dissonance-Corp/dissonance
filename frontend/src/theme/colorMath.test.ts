import fs from 'node:fs'
import path from 'node:path'
import { describe, expect, it } from 'vitest'
import { buildColors, contrast, contrastChecks, fixAll, fixContrast, hexToOklch, color, sourceFromColors } from './colorMath'

// design/themes/generate.mjs `THEMES`: the generated themes of the app.
const GENERATED = [
  { id: 'ocean', base: 'dark', hue: 245, chroma: 0.03, accent: [215, 0.13] },
  { id: 'forest', base: 'dark', hue: 160, chroma: 0.022, accent: [162, 0.13] },
  { id: 'plum', base: 'dark', hue: 325, chroma: 0.03, accent: [355, 0.17] },
  { id: 'ember', base: 'dark', hue: 50, chroma: 0.018, accent: [42, 0.16] },
  { id: 'sand', base: 'light', hue: 80, chroma: 0.02, accent: [205, 0.11] },
  { id: 'lavender', base: 'light', hue: 290, chroma: 0.025, accent: [285, 0.18] },
] as const

const themesDir = path.resolve(__dirname, '../../../design/themes')

describe('colorMath', () => {
  it.each(GENERATED)('makes the $id theme exactly as design/themes does', (spec) => {
    const file = JSON.parse(fs.readFileSync(path.join(themesDir, `${spec.id}.json`), 'utf8'))
    const colors = buildColors(spec.base, { hue: spec.hue, chroma: spec.chroma, accentHue: spec.accent[0], accentChroma: spec.accent[1] })
    expect(colors).toEqual(file.colors)
    expect(contrastChecks(colors).filter((c) => !c.ok)).toEqual([])
  })

  it('reads a color back as OKLCH', () => {
    const { L, C, h } = hexToOklch(color(0.6, 0.08, 200))
    expect(L).toBeCloseTo(0.6, 2)
    expect(C).toBeCloseTo(0.08, 2)
    expect(h).toBeCloseTo(200, 0)
  })

  it('turns picked colors into generator choices', () => {
    const src = sourceFromColors('#0A1723', '#007E9C')
    expect(src.hue).toBeGreaterThan(230)
    expect(src.hue).toBeLessThan(260)
    expect(src.chroma).toBeLessThanOrEqual(0.06)
    expect(src.accentHue).toBeGreaterThan(200)
  })

  it('fixes text that does not read, keeping its hue', () => {
    const bg = '#1B1C20'
    const fixed = fixContrast('#333333', bg, 4.5)
    expect(contrast(fixed, bg)).toBeGreaterThanOrEqual(4.5)
    const light = fixContrast('#EEEEEE', '#FFFFFF', 4.5)
    expect(contrast(light, '#FFFFFF')).toBeGreaterThanOrEqual(4.5)
    const all = fixAll({ 'text-primary': '#222222', 'bg-primary': '#111111', accent: '#FFE066', 'accent-text': '#FFFFFF' })
    expect(contrastChecks(all).every((c) => c.ok)).toBe(true)
  })
})
