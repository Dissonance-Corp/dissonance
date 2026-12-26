/**
 * Color theory for themes, in OKLCH (lightness, chroma, hue), where equal steps of lightness
 * look equal. The same algorithm as `design/themes/generate.mjs`, which makes the app's
 * generated themes (the tests check this one makes them too) and the native client's
 * `dissonance_core::theme_gen`: the theme editor builds a whole palette from a few choices,
 * and checks (and fixes) that text reads on its backgrounds.
 */

export type Colors = Record<string, string>
export type Base = 'dark' | 'light'

/** What the generator makes a theme from: the tint of the neutrals and the accent. */
export interface ThemeSource {
  /** Hue of the backgrounds (0–360) and how tinted they are (0 gray … ~0.06 colorful). */
  hue: number
  chroma: number
  /** Hue and chroma of the accent (buttons, selection, mentions). */
  accentHue: number
  accentChroma: number
}

// ---------------------------------------------------------------------------------------------
// OKLCH ⇄ sRGB (Björn Ottosson's OKLab)
// ---------------------------------------------------------------------------------------------

export function oklchToRgb(L: number, C: number, h: number): [number, number, number] {
  const a = C * Math.cos((h * Math.PI) / 180)
  const b = C * Math.sin((h * Math.PI) / 180)
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b
  const s_ = L - 0.0894841775 * a - 1.291485548 * b
  const l = l_ ** 3
  const m = m_ ** 3
  const s = s_ ** 3
  const lin = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ]
  return lin.map((c) => {
    const v = c <= 0.0031308 ? 12.92 * c : 1.055 * Math.max(c, 0) ** (1 / 2.4) - 0.055
    return Math.round(Math.min(1, Math.max(0, v)) * 255)
  }) as [number, number, number]
}

export function toHex(rgb: [number, number, number]): string {
  return '#' + rgb.map((c) => c.toString(16).padStart(2, '0')).join('').toUpperCase()
}

export function color(L: number, C: number, h: number): string {
  return toHex(oklchToRgb(L, C, h))
}

export function isHex(value: string): boolean {
  return /^#[0-9A-Fa-f]{6}$/.test(value)
}

function rgbOf(hex: string): [number, number, number] {
  return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as [number, number, number]
}

/** A `#RRGGBB` as OKLCH: what the editor's color pickers turn into generator choices. */
export function hexToOklch(hex: string): { L: number; C: number; h: number } {
  const lin = rgbOf(hex).map((c) => {
    const v = c / 255
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
  })
  const [r, g, b] = lin
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s
  const C = Math.sqrt(A * A + B * B)
  const h = ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360
  return { L, C, h }
}

// ---------------------------------------------------------------------------------------------
// WCAG contrast
// ---------------------------------------------------------------------------------------------

function luminance(hex: string): number {
  const [r, g, b] = rgbOf(hex).map((c) => c / 255)
  const lin = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p)
  return (x + 0.05) / (y + 0.05)
}

/**
 * The color of hue `h`, chroma `C`, starting at lightness `L` and moving by `step` until it
 * reads on `bg` at `min`:1 (the closest it gets, when no lightness does).
 */
function readable(L: number, C: number, h: number, bg: string, min: number, step: number): string {
  let l = L
  let best = color(l, C, h)
  for (let i = 0; i < 100; i++) {
    const c = color(l, C, h)
    if (contrast(c, bg) >= min) return c
    if (contrast(c, bg) > contrast(best, bg)) best = c
    l += step
  }
  return best
}

// ---------------------------------------------------------------------------------------------
// A theme from its choices (design/themes/generate.mjs `buildTheme`)
// ---------------------------------------------------------------------------------------------

/** Hues everyone reads the same way, whatever the theme. */
const STATUS = { success: 155, warning: 75, danger: 25, link: 240 }
const WHITE = '#FFFFFF'

export function buildColors(base: Base, src: ThemeSource): Colors {
  const { hue, chroma } = src
  const dark = base === 'dark'
  const n = (L: number, c = chroma) => color(L, c, hue)
  const s = dark
    ? { rail: 0.155, column: 0.18, primary: 0.2, field: 0.215, secondary: 0.22, line: 0.25, surface: 0.275, active: 0.31, hover: 0.335, border: 0.36 }
    : { rail: 0.9, column: 0.955, primary: 0.975, field: 0.995, secondary: 0.955, line: 0.895, surface: 0.93, active: 0.905, hover: 0.885, border: 0.86 }
  const bg = n(s.primary)
  const away = dark ? 0.01 : -0.01
  const text = {
    primary: readable(dark ? 0.97 : 0.22, chroma * 0.4, hue, bg, 12, away),
    normal: readable(dark ? 0.9 : 0.3, chroma * 0.5, hue, bg, 7, away),
    secondary: readable(dark ? 0.79 : 0.42, chroma * 0.6, hue, bg, 4.5, away),
    muted: readable(dark ? 0.68 : 0.5, chroma * 0.7, hue, bg, 4.5, away),
  }

  // The accent: the lightest that keeps white labels readable (4.5:1); hover a step darker.
  const ah = src.accentHue
  const ac = src.accentChroma
  const brand = readable(0.72, ac, ah, WHITE, 4.6, -0.005)
  let brandL = 0.5
  for (let l = 0.72; l > 0; l -= 0.005) {
    if (color(l, ac, ah) === brand) {
      brandL = l
      break
    }
  }
  const brandHover = color(brandL - 0.06, ac, ah)
  const brandText = readable(dark ? 0.82 : 0.45, ac * 0.7, ah, bg, 4.5, away)

  const fill = (h: number, c: number) => readable(0.7, c, h, WHITE, 3.2, -0.005)
  const asText = (h: number, c: number) => readable(dark ? 0.78 : 0.5, c, h, bg, 4.5, away)
  const success = fill(STATUS.success, 0.15)
  const warning = dark ? color(0.8, 0.15, STATUS.warning) : color(0.72, 0.16, STATUS.warning)
  const danger = fill(STATUS.danger, 0.19)
  const link = asText(STATUS.link, 0.14)

  return {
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
}

/** The generator's choices that come closest to a background and an accent picked as colors. */
export function sourceFromColors(background: string, accent: string): ThemeSource {
  const bg = hexToOklch(background)
  const ac = hexToOklch(accent)
  return {
    hue: Math.round(bg.h),
    // The neutrals stay neutrals: a strong background color becomes a tint.
    chroma: Math.round(Math.min(bg.C, 0.06) * 1000) / 1000,
    accentHue: Math.round(ac.h),
    accentChroma: Math.round(Math.min(Math.max(ac.C, 0.04), 0.3) * 1000) / 1000,
  }
}

/** Accent hues that go with a background hue (the wheel's harmonies). */
export function harmonies(hue: number): { id: 'analogous' | 'complementary' | 'triadic' | 'split'; hue: number }[] {
  const at = (d: number) => Math.round((hue + d + 360) % 360)
  return [
    { id: 'analogous', hue: at(-30) },
    { id: 'complementary', hue: at(180) },
    { id: 'triadic', hue: at(120) },
    { id: 'split', hue: at(150) },
  ]
}

// ---------------------------------------------------------------------------------------------
// Reading checks
// ---------------------------------------------------------------------------------------------

/** [foreground, background, minimum ratio, i18n key of what it is] (generate.mjs `PAIRS`). */
export const PAIRS: [string, string, number, string][] = [
  ['text-primary', 'bg-primary', 7, 'titles'],
  ['text-normal', 'bg-primary', 7, 'messages'],
  ['text-secondary', 'bg-primary', 4.5, 'secondary'],
  ['text-muted', 'bg-primary', 4.5, 'muted'],
  ['text-normal', 'bg-surface', 4.5, 'cards'],
  ['text-link', 'bg-primary', 4.5, 'links'],
  ['text-brand', 'bg-primary', 4.5, 'mentions'],
  ['text-danger', 'bg-primary', 4.5, 'errors'],
  ['text-success', 'bg-primary', 4.5, 'success'],
  ['text-warning', 'bg-primary', 4.5, 'warnings'],
  ['accent-text', 'accent', 4.5, 'button'],
]

export interface ContrastCheck {
  fg: string
  bg: string
  min: number
  what: string
  ratio: number
  ok: boolean
}

export function contrastChecks(colors: Colors): ContrastCheck[] {
  return PAIRS.filter(([fg, bg]) => isHex(colors[fg] ?? '') && isHex(colors[bg] ?? '')).map(([fg, bg, min, what]) => {
    const ratio = contrast(colors[fg], colors[bg])
    return { fg, bg, min, what, ratio, ok: ratio >= min }
  })
}

/**
 * `fg` moved in lightness (never in hue) until it reads on `bg` at `min`:1, toward black or
 * white, whichever gets there; unchanged when it already reads.
 */
export function fixContrast(fg: string, bg: string, min: number): string {
  if (contrast(fg, bg) >= min) return fg
  const { L, C, h } = hexToOklch(fg)
  const darkBg = luminance(bg) < 0.18
  for (const dir of darkBg ? [1, -1] : [-1, 1]) {
    for (let l = L; l >= 0 && l <= 1; l += 0.01 * dir) {
      const c = color(l, C, h)
      if (contrast(c, bg) >= min) return c
    }
  }
  return darkBg ? '#FFFFFF' : '#000000'
}

/** Every failing pair fixed (by moving the text, or the label on the accent). */
export function fixAll(colors: Colors): Colors {
  const out = { ...colors }
  for (const [fg, bg, min] of PAIRS) {
    if (isHex(out[fg] ?? '') && isHex(out[bg] ?? '')) out[fg] = fixContrast(out[fg], out[bg], min)
  }
  return out
}

/** A hover a step darker (lighter on a very dark color), for colors changed by hand. */
export function hoverOf(hex: string): string {
  const { L, C, h } = hexToOklch(hex)
  return color(L > 0.3 ? L - 0.06 : L + 0.06, C, h)
}
