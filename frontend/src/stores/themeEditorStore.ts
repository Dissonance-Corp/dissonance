import { create } from 'zustand'
import { buildColors, type Base, type Colors, type ThemeSource } from '@/theme/colorMath'
import { ALIASES, ELEMENT_TOKENS, isElementToken, setToken } from '@/theme/tokens'
import { useThemeStore } from '@/stores/themeStore'

/**
 * The theme editor (`components/theme/ThemeEditor`): a draft shown live over the whole app
 * (`themeStore.preview`), saved only on "Save".
 *
 * The draft comes from the generator (`source`: a background and an accent) plus the colors
 * changed by hand (`overrides`), which a new generation keeps until they are reset.
 */
export interface ThemeDraft {
  name: string
  description: string
  base: Base
  colors: Colors
  radius: number
  /** One of `theme/fonts.ts`. */
  font: string
  /** `default` or `pixel`. */
  style: string
  source: ThemeSource
  overrides: string[]
}

interface EditorState {
  open: boolean
  /** The theme of mine being changed; null for a new one. */
  editingId: string | null
  draft: ThemeDraft | null
  /** Changed since it opened. */
  dirty: boolean
  start: (draft: ThemeDraft, editingId?: string | null) => void
  /** Name, description, radius: no new colors. */
  patch: (patch: Partial<Pick<ThemeDraft, 'name' | 'description' | 'radius' | 'font' | 'style'>>) => void
  /** New generator choices (or base): the colors follow, keeping the ones changed by hand. */
  generate: (source: Partial<ThemeSource>, base?: Base) => void
  /** One color by hand (and its twins). */
  setColor: (token: string, value: string) => void
  /** Back to the generated color. */
  resetColor: (token: string) => void
  /** Many colors at once (contrast fixes): kept as changed by hand. */
  setColors: (colors: Colors) => void
  close: () => void
}

/** The generator's colors with the hand-made ones on top (and the elements, which it never makes). */
function merged(base: Base, source: ThemeSource, colors: Colors, overrides: string[]): Colors {
  const generated = buildColors(base, source)
  const out = { ...generated }
  for (const token of overrides) {
    if (colors[token]) Object.assign(out, setToken({}, token, colors[token]))
  }
  for (const { token } of ELEMENT_TOKENS) {
    if (colors[token]) out[token] = colors[token]
  }
  return out
}

function show(draft: ThemeDraft | null) {
  useThemeStore.getState().setPreview(draft ? { base: draft.base, colors: draft.colors, radius: draft.radius, font: draft.font, style: draft.style } : null)
}

export const useThemeEditorStore = create<EditorState>((set, get) => {
  const change = (draft: ThemeDraft) => {
    set({ draft, dirty: true })
    show(draft)
  }
  return {
    open: false,
    editingId: null,
    draft: null,
    dirty: false,
    start: (draft, editingId = null) => {
      set({ open: true, editingId, draft, dirty: false })
      show(draft)
    },
    patch: (patch) => {
      const d = get().draft
      if (d) change({ ...d, ...patch })
    },
    generate: (source, base) => {
      const d = get().draft
      if (!d) return
      const next = { ...d.source, ...source }
      const b = base ?? d.base
      // A new base: what was changed by hand belonged to the other one.
      const overrides = b === d.base ? d.overrides : []
      change({ ...d, base: b, source: next, overrides, colors: merged(b, next, d.colors, overrides) })
    },
    setColor: (token, value) => {
      const d = get().draft
      if (!d) return
      const overrides = d.overrides.includes(token) ? d.overrides : [...d.overrides, token]
      change({ ...d, overrides, colors: setToken(d.colors, token, value.toUpperCase()) })
    },
    resetColor: (token) => {
      const d = get().draft
      if (!d) return
      // An element back to following its role: it simply has no color of its own.
      if (isElementToken(token)) {
        const { [token]: _gone, ...colors } = d.colors
        change({ ...d, colors, overrides: d.overrides.filter((t) => t !== token) })
        return
      }
      const overrides = d.overrides.filter((t) => t !== token && !(ALIASES[token] ?? []).includes(t))
      change({ ...d, overrides, colors: merged(d.base, d.source, d.colors, overrides) })
    },
    setColors: (colors) => {
      const d = get().draft
      if (!d) return
      const changed = Object.keys(colors).filter((k) => colors[k] !== d.colors[k])
      const overrides = [...new Set([...d.overrides, ...changed])]
      change({ ...d, overrides, colors: { ...d.colors, ...colors } })
    },
    close: () => {
      set({ open: false, editingId: null, draft: null, dirty: false })
      show(null)
    },
  }
})
