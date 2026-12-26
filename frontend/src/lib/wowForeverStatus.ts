/**
 * Whether the WoW: Forever servers are up, read by our server from wowforeverstatus.com
 * (`GET /api/wow/forever-status`, `Dissonance.WowForeverStatus`). Shown in the rail only to
 * those who turn it on (`showWowStatus`, Settings > Games).
 */

export type WowServerStatus = 'online' | 'offline' | 'degraded' | 'unknown'

export interface WowForeverStatus {
  status: WowServerStatus
  rulesets: { id: string; name: string; status: WowServerStatus }[]
  checkedAt: Date | null
  trackerUrl: string
}

const TRACKER = 'https://worldofwarcraft.blizzard.com/en-us/forever/us/server-status'

/** How often the rail asks again (the server keeps one answer for a minute). */
export const WOW_STATUS_REFRESH_MS = 60_000

/** Colour of each status: the same as presence (online, away, busy, offline). */
export const WOW_STATUS_COLOR: Record<WowServerStatus, string> = {
  online: '#35C98A',
  degraded: '#F4B942',
  offline: '#F23F43',
  unknown: '#858B98',
}

function status(value: unknown): WowServerStatus {
  return value === 'online' || value === 'offline' || value === 'degraded' ? value : 'unknown'
}

/**
 * The servers came back: down (offline or unstable) before, online now. Nothing on the first
 * answer, nor from "unknown", which may only mean the tracker was out. The desktop app has the
 * same rule (`WowForeverStatus::came_back`).
 */
export function cameBack(before: WowServerStatus | undefined, now: WowServerStatus): boolean {
  return (before === 'offline' || before === 'degraded') && now === 'online'
}

export function parseWowForeverStatus(data: unknown): WowForeverStatus | null {
  if (!data || typeof data !== 'object') return null
  const d = data as Record<string, unknown>
  const rulesets = Array.isArray(d.rulesets)
    ? d.rulesets.flatMap((r) => {
        if (!r || typeof r !== 'object') return []
        const { id, name, status: s } = r as Record<string, unknown>
        if (typeof name !== 'string' || !name) return []
        return [{ id: typeof id === 'string' ? id : name, name, status: status(s) }]
      })
    : []
  const checked = typeof d.checkedAt === 'string' ? new Date(d.checkedAt) : null
  return {
    status: status(d.status),
    rulesets,
    checkedAt: checked && !Number.isNaN(checked.getTime()) ? checked : null,
    // Only Blizzard's page is ever linked.
    trackerUrl:
      typeof d.trackerUrl === 'string' && d.trackerUrl.startsWith('https://worldofwarcraft.blizzard.com/')
        ? d.trackerUrl
        : TRACKER,
  }
}
