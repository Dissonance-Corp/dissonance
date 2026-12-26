/**
 * Hosting plans (docs/hosting-plans.md), as the server tells them: the plan of a server,
 * its limits and usage (`GET /api/servers/:id/plan`), and the refusal when a limit is hit
 * (`403 {"error": "plan_limit", "limit": "members", "max": 20}`).
 *
 * Only an instance that charges for hosting has any of this: elsewhere a server's `plan`
 * is null and nothing here is shown.
 */

import i18n from '@/i18n'

export type PlanName = 'legacy' | 'free' | 'trial' | 'paid'

/** What a server has a count of. */
export type PlanUsageKey = 'members' | 'textChannels' | 'voiceChannels' | 'emojis' | 'stickers' | 'sounds'

/** A limit's name, as the server sends it. */
export type PlanLimitKey = PlanUsageKey | 'messagesShown' | 'gifSearchesPerDay' | 'ownedServers' | 'customCover' | 'clips'

export interface ServerPlan {
  plan: PlanName
  /** A paid server's seats: its member limit. */
  seats: number
  /** When the trial ends, for a server on trial. */
  trialEndsAt?: string | null
  /** A number for a limit, `false` for something the plan doesn't include; absent = not limited. */
  limits: Partial<Record<PlanLimitKey, number | boolean>>
  usage: Partial<Record<PlanUsageKey, number>>
}

// ── Refusals ─────────────────────────────────────────────────────────────────

/**
 * The message `apiFetch` throws for a plan refusal: "plan_limit:members:20" (no number for
 * something the plan doesn't include). Kept in the message so every place that already
 * shows `translateApiError(err.message)` explains it.
 */
export function planLimitCode(body: { limit?: unknown; max?: unknown }): string {
  const limit = typeof body.limit === 'string' ? body.limit : ''
  return typeof body.max === 'number' ? `plan_limit:${limit}:${body.max}` : `plan_limit:${limit}`
}

export interface PlanRefusal {
  limit: string
  max: number | null
}

/** The refusal in an error message, or null when it is some other error. */
export function parsePlanLimit(message: string | null | undefined): PlanRefusal | null {
  const match = /^plan_limit(?::([A-Za-z]*))?(?::(\d+))?$/.exec(message?.trim() ?? '')
  if (!match) return null
  return { limit: match[1] ?? '', max: match[2] ? Number(match[2]) : null }
}

/** Limits with a sentence of their own (`planLimit.*`); those in the first list name the number. */
const COUNTED = ['members', 'textChannels', 'voiceChannels', 'ownedServers', 'gifSearchesPerDay']
const NOT_INCLUDED = ['customCover', 'clips']

/** The refusal in the person's language. */
export function planLimitMessage({ limit, max }: PlanRefusal): string {
  if (COUNTED.includes(limit) && max !== null) return i18n.t(`planLimit.${limit}`, { max })
  if (NOT_INCLUDED.includes(limit)) return i18n.t(`planLimit.${limit}`)
  return i18n.t('planLimit.other')
}

// ── The plan page ────────────────────────────────────────────────────────────

const USAGE_ORDER: PlanUsageKey[] = ['members', 'textChannels', 'voiceChannels', 'emojis', 'stickers', 'sounds']

export interface UsageRow {
  key: PlanUsageKey
  used: number
  /** null: this plan doesn't limit it. */
  max: number | null
}

/** One row per thing the server has a count of, in the order the page shows them. */
export function usageRows(plan: ServerPlan): UsageRow[] {
  return USAGE_ORDER.map((key) => {
    const max = plan.limits[key]
    return { key, used: plan.usage[key] ?? 0, max: typeof max === 'number' ? max : null }
  })
}

/** How full a row is, 0 to 1 (a server over its limit, after falling back to free, is 1). */
export function usageFraction({ used, max }: UsageRow): number {
  if (max === null) return 0
  if (max <= 0) return 1
  return Math.min(1, used / max)
}

/** At (or over) its limit: nothing more fits. */
export function isFull({ used, max }: UsageRow): boolean {
  return max !== null && used >= max
}

export type PlanNote =
  | { key: 'messagesShown' | 'gifs'; max: number }
  | { key: 'customCover' | 'clips' }

/** What the plan limits besides the counts above: one sentence each (`plan.also.*`). */
export function planNotes(plan: ServerPlan): PlanNote[] {
  const { messagesShown, gifSearchesPerDay, customCover, clips } = plan.limits
  const notes: PlanNote[] = []
  if (typeof messagesShown === 'number') notes.push({ key: 'messagesShown', max: messagesShown })
  if (customCover === false) notes.push({ key: 'customCover' })
  if (clips === false) notes.push({ key: 'clips' })
  if (typeof gifSearchesPerDay === 'number') notes.push({ key: 'gifs', max: gifSearchesPerDay })
  return notes
}
