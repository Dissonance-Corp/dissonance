/**
 * The typefaces a theme can use. The files ship with the app (`public/fonts`, SIL OFL; the
 * native client bakes the same ones in, `theme::FONTS`), so no request leaves for a font
 * service. `inter` is the app's own (`src/index.css`), the body's default.
 */
export const FONTS = [
  { id: 'inter', family: null },
  { id: 'nunito', family: "'Dissonance Nunito'" },
  { id: 'atkinson', family: "'Dissonance Atkinson'" },
  { id: 'space-grotesk', family: "'Dissonance Space Grotesk'" },
  { id: 'jetbrains-mono', family: "'Dissonance JetBrains Mono'" },
] as const

export type FontId = (typeof FONTS)[number]['id']

export const DEFAULT_FONT: FontId = 'inter'

export function isFont(id: unknown): id is FontId {
  return FONTS.some((f) => f.id === id)
}

/** The CSS family of a font (null: the app's default stack). */
export function fontFamily(id: string | null | undefined): string | null {
  return FONTS.find((f) => f.id === id)?.family ?? null
}
