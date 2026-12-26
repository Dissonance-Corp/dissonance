import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { EXACT, EXACT_AS_TEXT, KEEP, LEGACY, tokenFor } from './colorMap'

const here = path.dirname(fileURLToPath(import.meta.url))
const frontend = path.resolve(here, '../..')
const dark: Record<string, string> = JSON.parse(
  fs.readFileSync(path.resolve(frontend, '../design/themes/dark.json'), 'utf8'),
).colors

describe('theme tokens', () => {
  it('themes.css is generated from design/themes', () => {
    // Throws (exit 1) when the JSON changed without running the generator.
    execFileSync(process.execPath, ['scripts/gen-theme-css.mjs', '--check'], { cwd: frontend, stdio: 'pipe' })
  })

  it('maps every exact color to the token with that dark value', () => {
    for (const [hex, token] of Object.entries({ ...EXACT, ...EXACT_AS_TEXT })) {
      expect(dark[token]?.toUpperCase(), `${hex} → ${token}`).toBe(hex)
    }
    for (const [hex, token] of Object.entries(LEGACY)) {
      expect(dark[token], `${hex} → ${token}`).toBeDefined()
    }
  })

  it('puts each color in one list only', () => {
    for (const hex of Object.keys(LEGACY)) {
      expect(EXACT[hex], hex).toBeUndefined()
      expect(KEEP.has(hex), hex).toBe(false)
    }
    for (const hex of Object.keys(EXACT)) expect(KEEP.has(hex), hex).toBe(false)
  })

  it('picks the text shade for status colors used as text', () => {
    expect(tokenFor('#35c98a', 'text')).toBe('text-success')
    expect(tokenFor('#35C98A', 'bg')).toBe('success')
    expect(tokenFor('#5865F2', 'bg')).toBeUndefined()
    expect(tokenFor('#5865F2', 'bg', { legacy: true })).toBe('brand')
    expect(tokenFor('#99AAB5', 'bg', { legacy: true })).toBeUndefined()
  })

  it('uses token classes instead of hex classes that have a token', () => {
    // `bg-[#2B2D33]` → `bg-bg-surface` (Discord-era colors too): scripts/swap-theme-colors.mjs --legacy.
    const found: string[] = []
    const walk = (dir: string) => {
      for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name)
        if (e.isDirectory()) {
          if (p !== here) walk(p)
        } else if (/\.tsx?$/.test(e.name)) {
          const re = /(?<![\w-])(bg|text|border(?:-[trblxy])?|divide|ring-offset|ring|outline|fill|stroke|placeholder|from|via|to|accent|caret|decoration)-\[(#[0-9a-fA-F]{6})\]/g
          for (const m of fs.readFileSync(p, 'utf8').matchAll(re)) {
            const util = m[1].startsWith('border') || m[1] === 'divide' ? 'border' : m[1]
            const token = tokenFor(m[2], util, { legacy: true })
            if (token) found.push(`${m[0]} → ${m[1]}-${token} (${path.relative(frontend, p)})`)
          }
        }
      }
    }
    walk(path.join(frontend, 'src'))
    expect(found).toEqual([])
  })

  it('knows every hex color in the app', () => {
    // A new hard-coded color must be a token, or listed in colorMap.ts as data to keep.
    const unknown = new Set<string>()
    const walk = (dir: string) => {
      for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, e.name)
        if (e.isDirectory()) {
          if (p !== here) walk(p)
        } else if (/\.(tsx?|css)$/.test(e.name) && e.name !== 'index.css') {
          for (const m of fs.readFileSync(p, 'utf8').matchAll(/#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b/g)) {
            let h = m[1].toUpperCase()
            if (h.length === 3) h = [...h].map((c) => c + c).join('')
            h = `#${h}`
            if (!EXACT[h] && !LEGACY[h] && !KEEP.has(h)) unknown.add(`${h} (${path.relative(frontend, p)})`)
          }
        }
      }
    }
    walk(path.join(frontend, 'src'))
    expect([...unknown]).toEqual([])
  })
})
