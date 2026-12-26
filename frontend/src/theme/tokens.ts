/**
 * The color tokens of a theme (design/themes/*.json), as the theme editor shows them: grouped
 * by what they paint. Some tokens are twins kept for older parts of the app (`brand` is the
 * accent, `bg-tertiary` the chat's background…): the editor shows one and the other follows.
 */

export const TOKEN_GROUPS: { id: 'backgrounds' | 'text' | 'accent' | 'status' | 'lines'; tokens: string[] }[] = [
  {
    id: 'backgrounds',
    tokens: ['bg-rail', 'bg-column', 'bg-primary', 'bg-secondary', 'bg-sidebar', 'bg-card', 'bg-field', 'bg-surface', 'bg-elevated', 'bg-hover', 'bg-active'],
  },
  { id: 'text', tokens: ['text-primary', 'text-normal', 'text-secondary', 'text-muted', 'text-link', 'text-brand', 'text-danger', 'text-success', 'text-warning'] },
  { id: 'accent', tokens: ['accent', 'accent-hover', 'accent-text'] },
  { id: 'status', tokens: ['online', 'idle', 'dnd', 'offline', 'success', 'success-hover', 'warning', 'danger', 'danger-hover'] },
  { id: 'lines', tokens: ['line', 'border', 'border-subtle'] },
]

/** Twin tokens: changing the key changes these too. */
export const ALIASES: Record<string, string[]> = {
  accent: ['brand'],
  'accent-hover': ['brand-hover'],
  'bg-primary': ['bg-tertiary'],
  'text-link': ['accent-link'],
}

/**
 * Single elements with a color of their own, optional: without one they follow their role
 * (`inherits`), or show nothing (`el-mine`), or a fixed default (`fallback`). The generator
 * never makes these: they stay as set.
 */
export const ELEMENT_TOKENS: { token: string; inherits: string | null; fallback: string | null }[] = [
  { token: 'el-send', inherits: 'accent', fallback: null },
  { token: 'el-mine', inherits: null, fallback: null },
  { token: 'el-sidebar', inherits: 'bg-column', fallback: null },
  { token: 'el-header', inherits: 'bg-column', fallback: null },
  { token: 'overlay', inherits: null, fallback: '#111214' },
  { token: 'moderation', inherits: null, fallback: '#E67E22' },
]

export function isElementToken(token: string): boolean {
  return ELEMENT_TOKENS.some((e) => e.token === token)
}

/** Every token a theme has (the shown ones, their twins and the elements). */
export const ALL_TOKENS: string[] = [
  ...TOKEN_GROUPS.flatMap((g) => g.tokens),
  ...Object.values(ALIASES).flat(),
  ...ELEMENT_TOKENS.map((e) => e.token),
]

/** `colors` with `token` (and its twins) set to `value`. */
export function setToken(colors: Record<string, string>, token: string, value: string): Record<string, string> {
  const out = { ...colors, [token]: value }
  for (const twin of ALIASES[token] ?? []) out[twin] = value
  return out
}

/** The corner radius a theme is drawn with (px, 0–24); the app's default is 8. */
export const DEFAULT_RADIUS = 8
export const MAX_RADIUS = 24
