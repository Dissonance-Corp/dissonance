/**
 * Which theme token replaces each hard-coded hex color in the components.
 *
 * Tokens are the keys of design/themes/*.json; in classes they follow the utility:
 * `bg-[#2B2D33]` → `bg-bg-surface`, `text-[#858B98]` → `text-text-muted`,
 * `border-[#3C3F48]/40` → `border-border/40`. The class swap (one area of the app per PR)
 * reads this map, and each PR removes the index.css patch rules it no longer needs.
 */

/**
 * Same color as the token in every theme: dark is the hex itself, and the light and AMOLED
 * values are the ones the index.css patch rules give that hex today. Swapping is a no-op.
 */
export const EXACT: Record<string, string> = {
  '#0E0F11': 'bg-rail',
  '#141518': 'bg-column',
  '#1E1F23': 'bg-field',
  '#23252A': 'line',
  '#1B1C20': 'bg-primary',
  '#202127': 'bg-secondary',
  '#2B2D33': 'bg-surface',
  '#34363E': 'bg-active',
  '#3B3E47': 'bg-hover',
  '#3C3F48': 'border',
  '#F2F3F5': 'text-primary',
  '#DBDEE1': 'text-normal',
  '#B5BAC3': 'text-secondary',
  '#858B98': 'text-muted',
  '#28A9F5': 'text-link',
  '#B9B1FF': 'text-brand',
  '#FF6B6E': 'text-danger',
  '#7667F5': 'brand',
  '#6554E6': 'brand-hover',
  '#F04747': 'danger',
  '#35C98A': 'success',
  '#2EB37A': 'success-hover',
  '#F4B942': 'warning',
}

/**
 * Status colors used as text get a darker shade in the light theme for contrast, so as
 * `text-`/`placeholder-`/`fill-` they map to the text token instead.
 */
export const EXACT_AS_TEXT: Record<string, string> = {
  '#35C98A': 'text-success',
  '#F4B942': 'text-warning',
}

/**
 * Discord-era leftovers, close to a token but not equal. These go last, in their own PR,
 * since swapping them changes the color slightly.
 */
export const LEGACY: Record<string, string> = {
  '#0F1013': 'bg-rail',
  '#111214': 'bg-rail',
  '#16171A': 'bg-column',
  '#17181B': 'bg-column',
  '#17181C': 'bg-column',
  '#1E1F22': 'bg-primary',
  '#232428': 'bg-secondary',
  '#24262C': 'bg-surface',
  '#25272D': 'bg-surface',
  '#2B2D31': 'bg-surface',
  '#2E3035': 'bg-surface',
  '#313338': 'bg-surface',
  '#35373C': 'bg-active',
  '#35373E': 'bg-active',
  '#3F4248': 'bg-active',
  '#404249': 'bg-hover',
  '#1F2023': 'line',
  '#4E5058': 'border',
  '#4E525C': 'border',
  '#E0E1E5': 'text-normal',
  '#E3E5E8': 'text-normal',
  '#B5BAC1': 'text-secondary',
  '#949BA4': 'text-muted',
  '#5C616B': 'text-muted',
  '#6B7180': 'text-muted',
  '#6D7078': 'text-muted',
  '#00A8FC': 'text-link',
  '#C9CDFB': 'text-brand',
  '#8E98FF': 'text-brand',
  '#8B7EF8': 'text-brand',
  '#5865F2': 'brand',
  '#4752C4': 'brand-hover',
  '#6455E8': 'brand-hover',
  '#6657E0': 'brand-hover',
  '#6657E5': 'brand-hover',
  '#6857EA': 'brand-hover',
  '#6858E5': 'brand-hover',
  '#6A5BE6': 'brand-hover',
  '#6A5BE8': 'brand-hover',
  '#F23F42': 'danger',
  '#F23F43': 'danger',
  '#DA373C': 'danger',
  '#D83C3C': 'danger-hover',
  '#C42F34': 'danger-hover',
  '#A12D31': 'danger-hover',
  '#FF8A8C': 'text-danger',
  '#23A55A': 'success',
  '#1F914F': 'success-hover',
  '#2EB37B': 'success-hover',
  '#F0B232': 'warning',
}

/**
 * Not theme colors: they stay hex. Role palette and default role color, game class and
 * item colors (WoW armory), brand logos (Google, macOS window buttons), annotation pen
 * colors, settings section accents and cover gradients, the landing page's fixed-dark
 * mock-up, the front page's game backdrop, the theme picker swatches and the profile banner
 * palette.
 *
 * Only Tailwind classes (`bg-[#…]`, `text-[#…]`…) are swapped: the same hex inside a string
 * of data (e.g. the banner palette's '#5865f2') is a value, not a theme color.
 */
export const KEEP = new Set<string>([
  '#000000', '#FFFFFF', '#99AAB5', '#1ABC9C', '#2ECC71', '#3498DB', '#9B59B6', '#E91E63',
  '#F1C40F', '#E67E22', '#E74C3C', '#95A5A6', '#607D8B', '#11806A', '#1F8B4C', '#206694',
  '#71368A', '#AD1457', '#C27C0E', '#A84300', '#992D22', '#979C9F', '#546E7A', '#B9651B',
  '#9D9D9D', '#FF8000', '#E6CC80', '#00CCFF', '#C79C6E', '#F58CBA', '#ABD473', '#FFF569',
  '#0070DE', '#0070DD', '#69CCF0', '#FF7D0A', '#C41F3B', '#00FF96', '#A330C9', '#33937F',
  '#9482C9', '#A335EE', '#1EFF00', '#FFD100', '#F8B700', '#4FB3D9', '#1B1D22', '#0E0F13',
  '#0B0B14', '#4A4A5C', '#FF6B6B', '#C0C0C0', '#CD7F32', '#4285F4', '#34A853', '#FBBC05',
  '#EA4335', '#3C4043', '#FF5F57', '#FEBC2E', '#28C840', '#57F287', '#FEE75C', '#ED4245',
  '#3BA55D', '#EB459E', '#FF7EB6', '#4E3FD0', '#98734D', '#4FB8DC', '#08080A',
  '#333333', '#4F5660', '#6B7080', '#9D93FF', '#2C1A5C', '#7A3A7E', '#E07A5F',
])

/** Token for `hex` in a `utility-[hex]` class used with `utility` (`bg`, `text`, `border`…), or undefined if it stays. */
export function tokenFor(hex: string, utility: string, { legacy = false } = {}): string | undefined {
  const h = hex.toUpperCase()
  const textual = utility === 'text' || utility === 'placeholder' || utility === 'fill'
  const token = (textual ? EXACT_AS_TEXT[h] : undefined) ?? EXACT[h] ?? (legacy ? LEGACY[h] : undefined)
  // Same rule for the Discord-era greens and yellows: as text they take the text shade.
  return textual && (token === 'success' || token === 'warning') ? `text-${token}` : token
}
