/**
 * Focus mode client: silence a server channel and read a short summary of what
 * was missed when it is opened again.
 *
 * While a channel is silenced the backend stops sending `new_server_message` to
 * the user, so there is no unread badge, sound or desktop notification.
 * Friend nudges (`nudge_received`) are a different event and keep working.
 */

import i18n from '@/i18n'

export interface FocusAuthor {
  authorId: string
  authorName: string | null
  count: number
}

export interface FocusLink {
  url: string
  authorName: string | null
  messageId: string
}

export interface FocusMention {
  messageId: string
  authorName: string | null
  kind: 'user' | 'everyone'
  preview: string
}

export interface FocusSummary {
  since: string
  total: number
  truncated: boolean
  authors: FocusAuthor[]
  links: FocusLink[]
  mentions: FocusMention[]
}

export interface MutedChannel {
  channelId: string
  mutedAt: string
  /** When the silence ends by itself; null = until turned back on. */
  mutedUntil?: string | null
}

/** What the user hears from a channel; one without a level follows its server's. */
export type NotificationLevel = 'all' | 'mentions' | 'none'

/** What the user wants to hear from a whole server (backend `ServerNotificationSetting`). */
export interface ServerNotifications {
  serverId: string
  muted: boolean
  /** When the silence ends by itself; null = until turned back on. */
  mutedUntil: string | null
  /** What its channels without a level of their own notify of. */
  level: NotificationLevel
  /** @everyone and @here are plain messages. */
  suppressEveryone: boolean
  /** No notice of calendar events that invite the whole server. */
  muteEvents: boolean
  /** Pushes on the phone while the app is closed. */
  mobilePush: boolean
}

export type ServerChoices = Pick<ServerNotifications, 'level' | 'suppressEveryone' | 'muteEvents' | 'mobilePush'>

/** A server whose notifications were never changed. */
export const defaultServerNotifications = (serverId: string): ServerNotifications => ({
  serverId,
  muted: false,
  mutedUntil: null,
  level: 'all',
  suppressEveryone: false,
  muteEvents: false,
  mobilePush: true,
})

export interface FocusState {
  muted: MutedChannel[]
  levels: { channelId: string; level: NotificationLevel }[]
  servers: ServerNotifications[]
}

/** True when the summary has nothing worth showing. */
export function isEmptySummary(summary: FocusSummary): boolean {
  return summary.total === 0
}

/** "5 mensagens" / "mais de 500 mensagens" headline for the summary banner. */
export function summaryHeadline(summary: FocusSummary): string {
  if (summary.total === 0) return i18n.t('focus.nothingNew')
  return i18n.t(summary.truncated ? 'focus.moreThan' : 'focus.newMessages', { count: summary.total })
}

/** Silenced channels (still in effect), per-channel levels and the servers' settings. */
export async function fetchFocusState(): Promise<FocusState> {
  try {
    const res = await fetch('/api/focus/muted', { credentials: 'include' })
    if (!res.ok) return { muted: [], levels: [], servers: [] }
    const data = (await res.json()) as Partial<FocusState>
    return { muted: data.muted ?? [], levels: data.levels ?? [], servers: data.servers ?? [] }
  } catch {
    return { muted: [], levels: [], servers: [] }
  }
}

/** Silences a channel for `minutes`, or until turned back on when omitted. */
export async function muteChannel(channelId: string, minutes?: number | null): Promise<MutedChannel | null> {
  try {
    const res = await fetch(`/api/channels/${encodeURIComponent(channelId)}/mute`, {
      method: 'PUT',
      credentials: 'include',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(minutes ? { minutes } : {}),
    })
    if (!res.ok) return null
    return (await res.json()) as MutedChannel
  } catch {
    return null
  }
}

export async function setNotificationLevel(channelId: string, level: NotificationLevel): Promise<boolean> {
  try {
    const res = await fetch(`/api/channels/${encodeURIComponent(channelId)}/notifications`, {
      method: 'PUT',
      credentials: 'include',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ level }),
    })
    return res.ok
  } catch {
    return false
  }
}

export async function unmuteChannel(channelId: string): Promise<boolean> {
  try {
    const res = await fetch(`/api/channels/${encodeURIComponent(channelId)}/mute`, {
      method: 'DELETE',
      credentials: 'include',
    })
    return res.ok
  } catch {
    return false
  }
}

async function serverRequest(serverId: string, path: string, method: string, body?: unknown): Promise<ServerNotifications | null> {
  try {
    const res = await fetch(`/api/servers/${encodeURIComponent(serverId)}/${path}`, {
      method,
      credentials: 'include',
      ...(body === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }),
    })
    return res.ok ? ((await res.json()) as ServerNotifications) : null
  } catch {
    return null
  }
}

/** Silences a whole server for `minutes`, or until turned back on when null. */
export const muteServer = (serverId: string, minutes: number | null) =>
  serverRequest(serverId, 'mute', 'PUT', minutes ? { minutes } : {})

export const unmuteServer = (serverId: string) => serverRequest(serverId, 'mute', 'DELETE')

export const updateServerNotifications = (serverId: string, choices: Partial<ServerChoices>) =>
  serverRequest(serverId, 'notifications', 'PUT', choices)

export async function fetchFocusSummary(
  channelId: string,
  signal?: AbortSignal
): Promise<FocusSummary | null> {
  try {
    const res = await fetch(`/api/channels/${encodeURIComponent(channelId)}/focus-summary`, {
      credentials: 'include',
      signal,
    })
    if (!res.ok) return null
    const data = (await res.json()) as { summary?: FocusSummary }
    return data.summary ?? null
  } catch {
    return null
  }
}
