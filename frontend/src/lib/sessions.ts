/** Settings › Sessions: what the server says about each signed-in device. */

export interface UserSession {
  id: string
  kind: 'desktop' | 'mobile' | 'browser' | 'unknown'
  name: string | null
  os: string | null
  createdAt: string
  lastSeenAt: string | null
  current: boolean
}

export const SESSIONS_COLOR = '#E67E22'

/** "Chrome · Windows", "Dissonance 0.8.4 · Linux", or "Aparelho desconhecido". */
export function deviceLabel(s: Pick<UserSession, 'name' | 'os'>, unknown: string): string {
  return [s.name, s.os].filter(Boolean).join(' · ') || unknown
}
