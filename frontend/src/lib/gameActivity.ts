/** Helpers for the game activity shown on profiles. */

import i18n from '@/i18n'

export interface DesktopBridge {
  isDesktop: boolean
  getCurrentGame: () => Promise<string | null>
  /** Windows. The game being played that has a window, with its icon. Absent in older desktop builds. */
  getGameShareInfo?: () => Promise<GameShareInfo | null>
  /** The World of Warcraft: Forever character the addon saved (null unless the user enabled the addon). */
  getWowCharacter?: () => Promise<unknown>
  /** The addon in the game is older than the one shipped with the app. Absent in older desktop builds. */
  getWowAddonStatus?: () => Promise<{ outdated: boolean; installed?: string | null; bundled?: string | null }>
  /** Installs the newer addon into the game. Resolves to true when it was updated. Absent in older desktop builds. */
  updateWowAddon?: () => Promise<boolean>
  /** Makes the next screen share go straight to that game's window. Resolves to false when it is gone. */
  armGameShare?: () => Promise<boolean>
  /** Shows the unread-message count on the app icon. Absent in older desktop builds. */
  setUnreadCount?: (count: number) => void
  /** Windows only. Shows the viewers' drawings over the screen being shared. Absent in older desktop builds. */
  startAnnotationOverlay?: (videoAspect: number, videoWidth?: number, videoHeight?: number) => Promise<boolean>
  stopAnnotationOverlay?: () => void
  sendAnnotation?: (event: unknown) => void
  /** Windows only: the window has no native frame and the page draws the title bar. */
  getWindowState?: () => Promise<DesktopWindowState | null>
  windowAction?: (action: DesktopWindowAction) => void
  /** Calls back on maximise, restore, fullscreen and focus changes; returns the way to stop. */
  onWindowState?: (callback: (state: DesktopWindowState) => void) => () => void
}

export interface GameShareInfo {
  game: string
  /** The game's icon as a data: URL, or '' when it could not be read. */
  icon: string
  /** The game's Steam app id, when it runs from a Steam library. Absent in older desktop builds. */
  steamAppId?: number | null
}

/** The icon `userId`'s desktop app sent for `game` (see `PUT /api/me/game-icon`). */
export function gameIconUrl(userId: string, game: string): string {
  return `/api/users/${encodeURIComponent(userId)}/game-icon?game=${encodeURIComponent(game)}`
}

/** The game's Steam cover (460×215); the server redirects to Steam's image. */
export function steamHeaderUrl(steamAppId: number): string {
  return `/api/steam/apps/${steamAppId}/header`
}

export interface DesktopWindowState {
  customTitleBar: boolean
  maximized: boolean
  fullscreen: boolean
  focused: boolean
}

export type DesktopWindowAction = 'minimize' | 'toggle-maximize' | 'close'

declare global {
  interface Window {
    dissonanceDesktop?: DesktopBridge
  }
}

/** The desktop shell bridge, or null when running in a regular browser. */
export function getDesktopBridge(): DesktopBridge | null {
  const bridge = typeof window !== 'undefined' ? window.dissonanceDesktop : undefined
  return bridge && bridge.isDesktop && typeof bridge.getCurrentGame === 'function' ? bridge : null
}

/** "12 h", "3 h 20 min", "45 min", "menos de 1 min". */
export function formatPlayTime(totalSeconds: number): string {
  const minutes = Math.floor(totalSeconds / 60)
  if (minutes < 1) return i18n.t('game.lessThanMinute')
  if (minutes < 60) return i18n.t('game.minutes', { m: minutes })
  const hours = Math.floor(minutes / 60)
  const rest = minutes % 60
  if (hours >= 100 || rest === 0) return i18n.t('game.hours', { h: hours })
  return i18n.t('game.hoursMinutes', { h: hours, m: rest })
}

/** A stable colour for a game without an icon of its own (hue from its name). */
export function gameColor(game: string): string {
  let h = 0
  for (const ch of game) h = (h * 31 + ch.charCodeAt(0)) % 360
  return `hsl(${h} 70% 58%)`
}
