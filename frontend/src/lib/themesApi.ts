import type { Base, Colors, ThemeSource } from '@/theme/colorMath'
import { isFont } from '@/theme/fonts'

/** How a theme is drawn besides its colors (backend `Dissonance.Themes.Data`). */
export const THEME_STYLES = ['default', 'pixel', 'fantasy', 'frost', 'parchment'] as const
export type ThemeStyle = (typeof THEME_STYLES)[number]

/** A style as stored, or `default` for anything else. */
export function styleOf(style: unknown): ThemeStyle {
  return (THEME_STYLES as readonly unknown[]).includes(style) ? (style as ThemeStyle) : 'default'
}

/**
 * A theme someone made (backend `Dissonance.Themes`): saved with their account, and in the
 * community gallery once published.
 */
export interface CustomTheme {
  id: string
  name: string
  description?: string | null
  base: Base
  colors: Colors
  radius: number
  /** One of `theme/fonts.ts` (`inter` when none was picked). */
  font?: string
  /** `pixel` for pixel art (bevelled corners, stars, a night landscape); `default` otherwise. */
  style?: string
  /** How the editor's generator made it (to edit it again from the same choices). */
  source?: ThemeSource | null
  /** Tokens changed by hand after generating: a new generation keeps them. */
  overrides: string[]
  published: boolean
  publishedAt?: string | null
  /** How many people use it (published ones). */
  uses: number
  mine: boolean
  author?: { id: string; name: string | null; avatarUrl?: string | null } | null
  updatedAt?: string
}

/** What is sent to save one. */
export type ThemeBody = Pick<CustomTheme, 'name' | 'base' | 'colors' | 'radius' | 'overrides' | 'font' | 'style'> & {
  description?: string | null
  source?: ThemeSource | null
}

export type GallerySort = 'popular' | 'new'

export class ThemeApiError extends Error {
  constructor(
    public code: string,
    public status: number
  ) {
    super(code)
  }
}

async function call<T>(path: string, init: RequestInit = {}): Promise<T> {
  let res: Response
  try {
    res = await fetch(path, {
      credentials: 'include',
      headers: init.body ? { 'content-type': 'application/json' } : undefined,
      ...init,
    })
  } catch {
    throw new ThemeApiError('network', 0)
  }
  if (res.status === 204) return undefined as T
  const body = await res.json().catch(() => ({}))
  if (!res.ok) throw new ThemeApiError(String(body?.error ?? 'unknown'), res.status)
  return body as T
}

export const themesApi = {
  mine: () => call<{ themes: CustomTheme[] }>('/api/themes/mine').then((r) => r.themes),
  gallery: (params: { sort: GallerySort; q?: string; base?: Base | null; page?: number }) => {
    const qs = new URLSearchParams({ sort: params.sort, page: String(params.page ?? 1) })
    if (params.q?.trim()) qs.set('q', params.q.trim())
    if (params.base) qs.set('base', params.base)
    return call<{ themes: CustomTheme[]; more: boolean }>(`/api/themes?${qs}`)
  },
  get: (id: string) => call<{ theme: CustomTheme }>(`/api/themes/${id}`).then((r) => r.theme),
  create: (body: ThemeBody) => call<{ theme: CustomTheme }>('/api/themes', { method: 'POST', body: JSON.stringify(body) }).then((r) => r.theme),
  update: (id: string, body: Partial<ThemeBody> & { published?: boolean }) =>
    call<{ theme: CustomTheme }>(`/api/themes/${id}`, { method: 'PATCH', body: JSON.stringify(body) }).then((r) => r.theme),
  remove: (id: string) => call<void>(`/api/themes/${id}`, { method: 'DELETE' }),
  use: (id: string) => call<{ theme: CustomTheme }>(`/api/themes/${id}/use`, { method: 'POST' }).then((r) => r.theme),
}

/** A theme as a file to share (Export / Import): what it looks like, nothing about who made it. */
export interface ThemeFile {
  dissonanceTheme: 1
  name: string
  description?: string | null
  base: Base
  colors: Colors
  radius: number
  font?: string
  style?: string
  source?: ThemeSource | null
  overrides?: string[]
}

export function toFile(t: Pick<CustomTheme, 'name' | 'description' | 'base' | 'colors' | 'radius' | 'source' | 'overrides' | 'font' | 'style'>): ThemeFile {
  return { dissonanceTheme: 1, name: t.name, description: t.description ?? null, base: t.base, colors: t.colors, radius: t.radius, font: t.font ?? 'inter', style: t.style ?? 'default', source: t.source ?? null, overrides: t.overrides }
}

/**
 * A shared file (or a native client's theme file: `id`/`name`/`base`/`colors`) read back, or
 * null when it isn't one. Only `#RRGGBB` colors of known tokens are kept.
 */
export function fromFile(text: string, knownTokens: string[]): ThemeBody | null {
  let raw: unknown
  try {
    raw = JSON.parse(text)
  } catch {
    return null
  }
  if (!raw || typeof raw !== 'object') return null
  const o = raw as Record<string, unknown>
  const colorsIn = o.colors
  if (!colorsIn || typeof colorsIn !== 'object') return null
  const colors: Colors = {}
  for (const [k, v] of Object.entries(colorsIn as Record<string, unknown>)) {
    if (knownTokens.includes(k) && typeof v === 'string' && /^#[0-9A-Fa-f]{6}$/.test(v)) colors[k] = v.toUpperCase()
  }
  if (Object.keys(colors).length === 0) return null
  const radius = typeof o.radius === 'number' ? Math.min(24, Math.max(0, Math.round(o.radius))) : 8
  const name = typeof o.name === 'string' && o.name.trim() ? o.name.trim().slice(0, 40) : 'Tema'
  return {
    name,
    description: typeof o.description === 'string' ? o.description.slice(0, 200) : null,
    base: o.base === 'light' ? 'light' : 'dark',
    colors,
    radius,
    font: isFont(o.font) ? o.font : 'inter',
    style: styleOf(o.style),
    source: null,
    overrides: [],
  }
}
