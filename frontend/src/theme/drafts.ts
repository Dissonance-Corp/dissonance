import { buildColors, sourceFromColors, type Base, type ThemeSource } from '@/theme/colorMath'
import type { ThemeInfo } from '@/theme/themeList'
import type { CustomTheme } from '@/lib/themesApi'
import type { ThemeDraft } from '@/stores/themeEditorStore'
import { DEFAULT_RADIUS } from '@/theme/tokens'

/** The generator's choices behind the app's generated themes (design/themes/generate.mjs). */
const GENERATED: Record<string, ThemeSource> = {
  ocean: { hue: 245, chroma: 0.03, accentHue: 215, accentChroma: 0.13 },
  forest: { hue: 160, chroma: 0.022, accentHue: 162, accentChroma: 0.13 },
  plum: { hue: 325, chroma: 0.03, accentHue: 355, accentChroma: 0.17 },
  ember: { hue: 50, chroma: 0.018, accentHue: 42, accentChroma: 0.16 },
  sand: { hue: 80, chroma: 0.02, accentHue: 205, accentChroma: 0.11 },
  lavender: { hue: 290, chroma: 0.025, accentHue: 285, accentChroma: 0.18 },
}

/** A new theme starting from one of the app's (its colors as they are). */
export function draftFromBuiltin(info: ThemeInfo, name: string): ThemeDraft {
  return {
    name,
    description: '',
    base: info.base,
    colors: { ...info.colors },
    radius: info.radius,
    font: 'inter',
    style: info.style,
    source: GENERATED[info.id] ?? sourceFromColors(info.colors['bg-primary'], info.colors.accent),
    overrides: [],
  }
}

/** One of my themes (or a copy of any custom one) in the editor. */
export function draftFromCustom(t: CustomTheme, name = t.name): ThemeDraft {
  return {
    name,
    description: t.description ?? '',
    base: t.base,
    colors: { ...t.colors },
    radius: t.radius,
    font: t.font ?? 'inter',
    style: t.style ?? 'default',
    source: t.source ?? sourceFromColors(t.colors['bg-primary'] ?? '#1B1C20', t.colors.accent ?? '#7667F5'),
    overrides: [...t.overrides],
  }
}

/** A surprise: a random hue for the backgrounds and a harmony of it for the accent. */
export function randomSource(): ThemeSource {
  const hue = Math.floor(Math.random() * 360)
  const turns = [-30, 30, 150, 180, 210, 120]
  return {
    hue,
    chroma: Math.round((0.01 + Math.random() * 0.035) * 1000) / 1000,
    accentHue: Math.round((hue + turns[Math.floor(Math.random() * turns.length)] + 360) % 360),
    accentChroma: Math.round((0.11 + Math.random() * 0.1) * 1000) / 1000,
  }
}

/** A blank theme of a base, generated from `source`. */
export function draftFromSource(base: Base, source: ThemeSource, name: string): ThemeDraft {
  return { name, description: '', base, colors: buildColors(base, source), radius: DEFAULT_RADIUS, font: 'inter', style: 'default', source, overrides: [] }
}
