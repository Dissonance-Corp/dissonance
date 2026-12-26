import { create } from 'zustand'
import { THEME_LIST } from '@/theme/themeList'
import { ALL_TOKENS, DEFAULT_RADIUS } from '@/theme/tokens'
import { styleOf, themesApi, type CustomTheme } from '@/lib/themesApi'
import { fontFamily } from '@/theme/fonts'
import type { Base, Colors } from '@/theme/colorMath'

/**
 * The theme on screen: one of design/themes (`THEME_LIST`), or a custom one (`custom:<id>`:
 * made by me, or used from the community gallery). Custom themes are cached in this browser so
 * the first paint already has them; mine come from the account (`loadMine`).
 *
 * A custom theme puts its colors on the page as the same CSS variables the built-in themes
 * set (`--color-*`), over the built-in of its base (dark or light), and scales the corners
 * (`--radius-*`). While the editor is open, or a gallery theme is being tried, `preview` is
 * shown instead, without saving anything.
 */
export type Theme = string

const CUSTOM = 'custom:'

export function isCustomTheme(id: string): boolean {
  return id.startsWith(CUSTOM)
}

export function customThemeId(id: string): string {
  return id.slice(CUSTOM.length)
}

export function customKey(id: string): Theme {
  return `${CUSTOM}${id}`
}

/** `id` when it is a theme this build has (or a custom one), else dark. */
export function knownTheme(id: string | null | undefined): Theme {
  if (id && isCustomTheme(id)) return id
  return THEME_LIST.some((t) => t.id === id) ? (id as Theme) : 'dark'
}

/** Whether a built-in theme is light or dark: the rules for light backgrounds follow it. */
export function themeBase(id: string): Base {
  return THEME_LIST.find((t) => t.id === id)?.base ?? 'dark'
}

/** What a theme looks like: enough to put it on screen. */
export interface ThemeLook {
  base: Base
  colors: Colors
  radius: number
  /** One of `theme/fonts.ts`; the app's default when absent. */
  font?: string
  /** `pixel`: bevelled corners and the pixel art (index.css `[data-theme-style]`). */
  style?: string
}

// Tailwind's corner sizes at the default radius (8 px): a theme's radius scales them all.
const RADII: [string, number][] = [
  ['xs', 0.125],
  ['sm', 0.25],
  ['md', 0.375],
  ['lg', 0.5],
  ['xl', 0.75],
  ['2xl', 1],
  ['3xl', 1.5],
  ['4xl', 2],
]

function clearCustom(root: HTMLElement) {
  for (const token of ALL_TOKENS) root.style.removeProperty(`--color-${token}`)
  for (const [name] of RADII) root.style.removeProperty(`--radius-${name}`)
  root.style.removeProperty('--font-ui')
}

/** Puts a theme on the page. */
function paint(builtin: Theme, look: ThemeLook | null) {
  if (typeof document === 'undefined') return
  const root = document.documentElement
  clearCustom(root)
  if (!look) {
    root.setAttribute('data-theme', builtin)
    root.setAttribute('data-theme-base', themeBase(builtin))
    root.setAttribute('data-theme-style', THEME_LIST.find((t) => t.id === builtin)?.style ?? 'default')
    return
  }
  root.setAttribute('data-theme-style', styleOf(look.style))
  // The built-in of its base underneath: any token it lacks comes from there.
  root.setAttribute('data-theme', look.base === 'light' ? 'light' : 'dark')
  root.setAttribute('data-theme-base', look.base)
  for (const [token, value] of Object.entries(look.colors)) {
    if (ALL_TOKENS.includes(token) && /^#[0-9A-Fa-f]{6}$/.test(value)) root.style.setProperty(`--color-${token}`, value)
  }
  const family = fontFamily(look.font)
  if (family) root.style.setProperty('--font-ui', family)
  const factor = Math.min(Math.max(look.radius, 0), 24) / DEFAULT_RADIUS
  if (factor !== 1) {
    for (const [name, rem] of RADII) root.style.setProperty(`--radius-${name}`, `${(rem * factor).toFixed(4)}rem`)
  }
}

interface ThemeState {
  theme: Theme
  setTheme: (theme: Theme) => void
  fontScale: number
  setFontScale: (scale: number) => void
  /** My themes and the community ones I use, by id. */
  customThemes: Record<string, CustomTheme>
  /** Shown instead of the theme while editing or trying one; nothing is saved. */
  preview: ThemeLook | null
  setPreview: (look: ThemeLook | null) => void
  /** My themes from the account (on every sign-in). */
  loadMine: () => Promise<void>
  putCustom: (theme: CustomTheme) => void
  removeCustom: (id: string) => void
}

const STORAGE_KEY = 'dissonance-theme'
const FONT_SCALE_KEY = 'dissonance-font-scale'
const CUSTOM_KEY = 'dissonance-custom-themes'

function read(key: string): string | null {
  try {
    return typeof localStorage !== 'undefined' ? localStorage.getItem(key) : null
  } catch {
    return null
  }
}

function write(key: string, value: string) {
  try {
    if (typeof localStorage !== 'undefined') localStorage.setItem(key, value)
  } catch {
    // Storage unavailable: it still applies for this session.
  }
}

function readCustom(): Record<string, CustomTheme> {
  try {
    const parsed = JSON.parse(read(CUSTOM_KEY) ?? '{}')
    return parsed && typeof parsed === 'object' ? parsed : {}
  } catch {
    return {}
  }
}

function readInitialFontScale(): number {
  const raw = read(FONT_SCALE_KEY)
  const val = raw ? parseFloat(raw) : 1.0
  return Number.isFinite(val) ? Math.min(Math.max(val, 0.8), 1.4) : 1.0
}

/** The look of `theme` (null for a built-in one, or a custom one no longer known). */
function lookOf(theme: Theme, custom: Record<string, CustomTheme>): ThemeLook | null {
  if (!isCustomTheme(theme)) return null
  const t = custom[customThemeId(theme)]
  return t ? { base: t.base, colors: t.colors, radius: t.radius, font: t.font, style: t.style } : null
}

const initialCustom = readCustom()
// A custom theme this browser no longer has shows as dark until the account's themes arrive.
const initialTheme = knownTheme(read(STORAGE_KEY))
const initialFontScale = readInitialFontScale()

paint(isCustomTheme(initialTheme) ? 'dark' : initialTheme, lookOf(initialTheme, initialCustom))
if (typeof document !== 'undefined') {
  document.documentElement.style.setProperty('--font-scale', String(initialFontScale))
}

export const useThemeStore = create<ThemeState>((set, get) => {
  const repaint = () => {
    const { theme, customThemes, preview } = get()
    paint(isCustomTheme(theme) ? 'dark' : theme, preview ?? lookOf(theme, customThemes))
  }
  const saveCustom = (customThemes: Record<string, CustomTheme>) => write(CUSTOM_KEY, JSON.stringify(customThemes))

  return {
    theme: initialTheme,
    setTheme: (theme) => {
      write(STORAGE_KEY, theme)
      set({ theme })
      repaint()
      // A community theme: it counts as used (once per person, on the server).
      const custom = isCustomTheme(theme) ? get().customThemes[customThemeId(theme)] : undefined
      if (custom && !custom.mine && custom.published) {
        void themesApi
          .use(custom.id)
          .then((fresh) => get().putCustom({ ...fresh, mine: false }))
          .catch(() => {})
      }
    },
    fontScale: initialFontScale,
    setFontScale: (scale) => {
      const rounded = Math.round(Math.min(Math.max(scale, 0.8), 1.4) * 20) / 20
      write(FONT_SCALE_KEY, String(rounded))
      if (typeof document !== 'undefined') document.documentElement.style.setProperty('--font-scale', String(rounded))
      set({ fontScale: rounded })
    },
    customThemes: initialCustom,
    preview: null,
    setPreview: (preview) => {
      set({ preview })
      repaint()
    },
    loadMine: async () => {
      let mine: CustomTheme[]
      try {
        mine = await themesApi.mine()
      } catch {
        return
      }
      // Mine come from the account; the community ones I use stay as they were.
      const kept = Object.fromEntries(Object.entries(get().customThemes).filter(([, t]) => !t.mine))
      const customThemes = { ...kept, ...Object.fromEntries(mine.map((t) => [t.id, t])) }
      saveCustom(customThemes)
      set({ customThemes })
      // The theme I picked was mine and is gone (deleted on another device): back to dark.
      const { theme } = get()
      if (isCustomTheme(theme) && !customThemes[customThemeId(theme)]) get().setTheme('dark')
      else repaint()
    },
    putCustom: (theme) => {
      const customThemes = { ...get().customThemes, [theme.id]: theme }
      saveCustom(customThemes)
      set({ customThemes })
      repaint()
    },
    removeCustom: (id) => {
      const { [id]: _gone, ...customThemes } = get().customThemes
      saveCustom(customThemes)
      set({ customThemes })
      if (get().theme === customKey(id)) get().setTheme('dark')
      else repaint()
    },
  }
})
