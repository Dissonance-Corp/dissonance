#!/usr/bin/env node
// Builds the color themes of design/themes from a few choices each, with color theory
// rather than by eye, and checks every one for contrast:
//
//   node design/themes/generate.mjs           write the JSON files listed in THEMES
//   node design/themes/generate.mjs --check   exit 1 if a file differs from what this makes
//
// Everything is worked out in OKLCH (lightness, chroma, hue), where equal steps of lightness
// look equal, unlike HSL:
//
// * Neutrals are tinted with the theme's hue at a low chroma, so the whole window has one
//   temperature; the surfaces go up (dark themes) or down (light) in even lightness steps,
//   which gives depth without jumps.
// * The accent follows a harmony with that hue: analogous (next to it on the wheel, calm) or
//   complementary (opposite, lively). Its lightness is the highest at which white text on it
//   still reads (WCAG AA, 4.5:1), so buttons keep white labels in every theme.
// * Status colors keep the hues everyone knows (green, amber, red, blue links) and only change
//   lightness: as fills (white text on them) and as text (on the theme's background).
// * Every pair that must read is checked against WCAG: body text 7:1, the rest 4.5:1. A color
//   that fails is moved in lightness until it passes, never in hue.
//
// dark, light, amoled and high-contrast are hand-made and not touched here.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))

// ---------------------------------------------------------------------------------------------
// OKLCH ⇄ sRGB (Björn Ottosson's OKLab)
// ---------------------------------------------------------------------------------------------

function oklchToRgb(L, C, h) {
  const a = C * Math.cos((h * Math.PI) / 180)
  const b = C * Math.sin((h * Math.PI) / 180)
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b
  const s_ = L - 0.0894841775 * a - 1.291485548 * b
  const l = l_ ** 3, m = m_ ** 3, s = s_ ** 3
  const lin = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ]
  return lin.map((c) => {
    const v = c <= 0.0031308 ? 12.92 * c : 1.055 * Math.max(c, 0) ** (1 / 2.4) - 0.055
    return Math.round(Math.min(1, Math.max(0, v)) * 255)
  })
}

const hex = (rgb) => '#' + rgb.map((c) => c.toString(16).padStart(2, '0')).join('').toUpperCase()
const color = (L, C, h) => hex(oklchToRgb(L, C, h))

// ---------------------------------------------------------------------------------------------
// WCAG contrast
// ---------------------------------------------------------------------------------------------

function luminance(hexColor) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hexColor.slice(i, i + 2), 16) / 255)
  const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

export function contrast(a, b) {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p)
  return (x + 0.05) / (y + 0.05)
}

/** The color of hue `h`, chroma `C`, starting at lightness `L` and moving by `step` until it reads on `bg` at `min`:1. */
function readable(L, C, h, bg, min, step) {
  let l = L
  for (let i = 0; i < 100; i++) {
    const c = color(l, C, h)
    if (contrast(c, bg) >= min) return c
    l += step
  }
  throw new Error(`no lightness of hue ${h} reads ${min}:1 on ${bg}`)
}

// ---------------------------------------------------------------------------------------------
// A theme from its choices
// ---------------------------------------------------------------------------------------------

/** Hues everyone reads the same way, whatever the theme. */
const STATUS = { success: 155, warning: 75, danger: 25, link: 240 }
const WHITE = '#FFFFFF'

/**
 * `base`: 'dark' | 'light'. `hue`/`chroma`: the tint of the neutrals. `accent`: [hue, chroma]
 * of the brand color (its lightness is found). `brandText`: chroma of the accent as text.
 */
export function buildTheme({ id, name, base, hue, chroma, accent }) {
  const dark = base === 'dark'
  // The surfaces, in even lightness steps (dark goes up from the rail, light goes down from the page).
  const n = (L, c = chroma) => color(L, c, hue)
  const s = dark
    ? { rail: 0.155, column: 0.18, primary: 0.2, field: 0.215, secondary: 0.22, line: 0.25, surface: 0.275, active: 0.31, hover: 0.335, border: 0.36 }
    : { rail: 0.9, column: 0.955, primary: 0.975, field: 0.995, secondary: 0.955, line: 0.895, surface: 0.93, active: 0.905, hover: 0.885, border: 0.86 }
  const bg = n(s.primary)
  // Text: a little more of the hue at the top, less as it fades.
  const text = dark
    ? { primary: n(0.97, chroma * 0.4), normal: n(0.9, chroma * 0.5), secondary: n(0.79, chroma * 0.6), muted: n(0.68, chroma * 0.7) }
    : { primary: n(0.22, chroma * 1.4), normal: n(0.3, chroma * 1.3), secondary: n(0.42, chroma * 1.2), muted: n(0.5, chroma) }
  // Lighter is worse for text on dark backgrounds and better on light ones: step away from bg.
  const away = dark ? 0.01 : -0.01
  text.primary = readable(dark ? 0.97 : 0.22, chroma * 0.4, hue, bg, 12, away)
  text.normal = readable(dark ? 0.9 : 0.3, chroma * 0.5, hue, bg, 7, away)
  text.secondary = readable(dark ? 0.79 : 0.42, chroma * 0.6, hue, bg, 4.5, away)
  text.muted = readable(dark ? 0.68 : 0.5, chroma * 0.7, hue, bg, 4.5, away)

  // The accent: the lightest that keeps white labels readable (4.5:1); hover a step darker.
  const [ah, ac] = accent
  const brand = readable(0.72, ac, ah, WHITE, 4.6, -0.005)
  const brandL = (() => {
    for (let l = 0.72; l > 0; l -= 0.005) if (color(l, ac, ah) === brand) return l
    return 0.5
  })()
  const brandHover = color(brandL - 0.06, ac, ah)
  const brandText = readable(dark ? 0.82 : 0.45, ac * 0.7, ah, bg, 4.5, away)

  // Status: fills keep white text readable; text versions read on the background.
  const fill = (h, c) => readable(0.7, c, h, WHITE, 3.2, -0.005)
  const asText = (h, c) => readable(dark ? 0.78 : 0.5, c, h, bg, 4.5, away)
  const success = fill(STATUS.success, 0.15)
  const warning = dark ? color(0.8, 0.15, STATUS.warning) : color(0.72, 0.16, STATUS.warning)
  const danger = fill(STATUS.danger, 0.19)
  const link = asText(STATUS.link, 0.14)

  const colors = {
    'bg-rail': n(s.rail),
    'bg-column': n(s.column),
    'bg-field': n(s.field),
    line: n(s.line),
    'bg-primary': bg,
    'bg-sidebar': n(s.secondary),
    'bg-secondary': n(s.secondary),
    'bg-tertiary': bg,
    'bg-surface': n(s.surface),
    'bg-elevated': n(s.active),
    'bg-hover': n(s.hover),
    'bg-active': n(s.active),
    'bg-card': n(s.secondary),
    'text-primary': text.primary,
    'text-normal': text.normal,
    'text-secondary': text.secondary,
    'text-muted': text.muted,
    'text-link': link,
    'text-brand': brandText,
    'text-danger': asText(STATUS.danger, 0.17),
    'text-success': asText(STATUS.success, 0.14),
    'text-warning': asText(STATUS.warning, 0.15),
    brand,
    'brand-hover': brandHover,
    accent: brand,
    'accent-hover': brandHover,
    'accent-text': WHITE,
    'accent-link': link,
    online: success,
    idle: warning,
    dnd: danger,
    offline: text.muted,
    danger,
    'danger-hover': color(0.52, 0.19, STATUS.danger),
    warning,
    success,
    'success-hover': color(0.55, 0.14, STATUS.success),
    border: n(s.border),
    'border-subtle': n(s.surface),
  }
  return { id, name, base, colors, radius: 8 }
}

// ---------------------------------------------------------------------------------------------
// The checks every theme (generated or not) must pass
// ---------------------------------------------------------------------------------------------

/** [foreground, background, minimum ratio, what it is]. */
export const PAIRS = [
  ['text-primary', 'bg-primary', 7, 'títulos'],
  ['text-normal', 'bg-primary', 7, 'texto das mensagens'],
  ['text-secondary', 'bg-primary', 4.5, 'texto secundário'],
  ['text-muted', 'bg-primary', 4.5, 'texto apagado'],
  ['text-normal', 'bg-surface', 4.5, 'texto em cartões'],
  ['text-link', 'bg-primary', 4.5, 'links'],
  ['text-brand', 'bg-primary', 4.5, 'menções'],
  ['text-danger', 'bg-primary', 4.5, 'erros'],
  ['text-success', 'bg-primary', 4.5, 'sucesso'],
  ['text-warning', 'bg-primary', 4.5, 'avisos'],
  ['accent-text', 'accent', 4.5, 'botão principal'],
]

/** The pairs of `colors` that read worse than they must. */
export function contrastProblems(colors) {
  return PAIRS.filter(([fg, bg, min]) => colors[fg] && colors[bg] && contrast(colors[fg], colors[bg]) < min).map(
    ([fg, bg, min, what]) => `${what}: ${fg} ${colors[fg]} em ${bg} ${colors[bg]} = ${contrast(colors[fg], colors[bg]).toFixed(2)}:1 (mínimo ${min}:1)`
  )
}

// ---------------------------------------------------------------------------------------------
// The generated themes
// ---------------------------------------------------------------------------------------------

/**
 * Each: the neutral hue and the accent's harmony with it.
 *
 * * Oceano (dark): blue-slate neutrals (235°) and a cyan accent (210°): analogous, cool, calm.
 * * Floresta (dark): green-gray neutrals (160°) and an emerald accent (165°): analogous, soft on the eyes.
 * * Ameixa (dark): plum neutrals (320°) and a rose accent (355°): analogous warm, evening.
 * * Brasa (dark): warm charcoal (45°) and a copper-orange accent (40°): analogous, fireplace.
 * * Areia (light): sand neutrals (80°) and a deep teal accent (205°): complementary, warm page, cool action.
 * * Lavanda (light): lilac neutrals (290°) and a violet accent (285°): analogous, the brand's family.
 */
export const THEMES = [
  { id: 'ocean', name: 'Oceano', base: 'dark', hue: 245, chroma: 0.03, accent: [215, 0.13] },
  { id: 'forest', name: 'Floresta', base: 'dark', hue: 160, chroma: 0.022, accent: [162, 0.13] },
  { id: 'plum', name: 'Ameixa', base: 'dark', hue: 325, chroma: 0.03, accent: [355, 0.17] },
  { id: 'ember', name: 'Brasa', base: 'dark', hue: 50, chroma: 0.018, accent: [42, 0.16] },
  { id: 'sand', name: 'Areia', base: 'light', hue: 80, chroma: 0.02, accent: [205, 0.11] },
  { id: 'lavender', name: 'Lavanda', base: 'light', hue: 290, chroma: 0.025, accent: [285, 0.18] },
]

function fileFor(theme) {
  return path.join(here, `${theme.id}.json`)
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  let failed = false
  for (const spec of THEMES) {
    const theme = buildTheme(spec)
    const problems = contrastProblems(theme.colors)
    if (problems.length) {
      failed = true
      console.error(`${theme.id}:\n  ${problems.join('\n  ')}`)
    }
    const json = JSON.stringify(theme, null, 2) + '\n'
    if (process.argv.includes('--check')) {
      const current = fs.existsSync(fileFor(theme)) ? fs.readFileSync(fileFor(theme), 'utf8') : ''
      if (current !== json) {
        failed = true
        console.error(`${theme.id}.json differs from what generate.mjs makes`)
      }
    } else {
      fs.writeFileSync(fileFor(theme), json)
      console.log(`${theme.id}.json`)
    }
  }
  if (failed) process.exit(1)
}
