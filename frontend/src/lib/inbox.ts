/**
 * The inbox (`/api/inbox`, backend `Dissonance.Inbox`): mentions, replies, reminders that
 * came due, calendar notices, friend requests and nudges, kept on the server so every device
 * shows the same list. Kept current by `inbox_item` / `inbox_read` / `inbox_removed` on
 * `user:<id>` (`useUserNotifications`).
 */

import type { TFunction } from 'i18next'
import { dateLocale } from '@/i18n'
import { formatWhen } from '@/lib/calendar'

export type InboxKind = 'mention' | 'reply' | 'reminder' | 'calendar' | 'friend_request' | 'friend_accepted' | 'nudge' | 'billing'

/** A mention or a reply in a channel. */
export interface MessageData {
  serverId: string
  serverName?: string | null
  channelId: string
  channelName?: string | null
  /** A thread's message: the text channel it hangs off. */
  parentChannelId?: string | null
  messageId: string
  authorId?: string | null
  authorName?: string | null
  authorAvatar?: string | null
  /** The message's start ("" for one with only attachments). */
  preview?: string
  /** By @everyone/@here, not by name. */
  everyone?: boolean
}

/** A "remind me" on a message that came due (`lib/reminders`). */
export interface ReminderData {
  scope: 'channel' | 'dm'
  serverId: string | null
  channelId: string
  messageId: string
  authorName: string | null
  preview: string
}

export type CalendarNotice =
  | 'added'
  | 'invited'
  | 'canceled'
  | 'tomorrow'
  | 'soon'
  | 'accepted'
  | 'refused'
  | 'back'
  | 'declined'

export interface CalendarData {
  notice: CalendarNotice
  eventId: string
  title: string
  startsAt: string
  serverName?: string | null
  by?: string | null
  byId?: string | null
}

/** A friend request, an accepted one, a nudge: who. */
export interface PersonData {
  fromId: string
  fromName: string | null
  fromAvatar: string | null
  friendshipId?: string
}

/** About the hosting plan of a server (docs/hosting-plans.md): which notice, and the server. */
export interface BillingData {
  notice: 'payment_failed' | 'trial_ending' | 'back_to_free' | 'supporter_ended' | 'seats_kept'
  serverId: string
  serverName?: string | null
  /** The end of the trial (`trial_ending`), or until when the seats kept are paid at least. */
  endsAt?: string | null
  /** Supporters: the seats the server has now (`supporter_ended`), or the ones kept (`seats_kept`). */
  seats?: number | null
  /** Supporters: who paid, or still pays (null for an account that is gone). */
  name?: string | null
}

interface Base<K extends InboxKind, D> {
  id: string
  kind: K
  read: boolean
  createdAt: string
  data: D
}

export type InboxItem =
  | Base<'mention' | 'reply', MessageData>
  | Base<'reminder', ReminderData>
  | Base<'calendar', CalendarData>
  | Base<'friend_request' | 'friend_accepted' | 'nudge', PersonData>
  | Base<'billing', BillingData>

export interface InboxPage {
  items: InboxItem[]
  unread: number
}

/** Which kinds a tab of the panel shows (`undefined`: all). */
export type InboxTab = 'all' | 'mentions'
export const TAB_KINDS: Record<InboxTab, InboxKind[] | undefined> = {
  all: undefined,
  mentions: ['mention', 'reply'],
}

export const PAGE_SIZE = 30

async function call(path: string, init?: RequestInit): Promise<Response> {
  const res = await fetch(path, { credentials: 'include', ...init })
  if (!res.ok) throw new Error(`inbox ${res.status}`)
  return res
}

export async function fetchInbox(opts: { before?: string; kinds?: InboxKind[] } = {}): Promise<InboxPage> {
  const params = new URLSearchParams({ limit: String(PAGE_SIZE) })
  if (opts.before) params.set('before', opts.before)
  if (opts.kinds) params.set('kinds', opts.kinds.join(','))
  const res = await call(`/api/inbox?${params}`)
  return (await res.json()) as InboxPage
}

export async function markInboxRead(target: { ids: string[] } | { all: true }): Promise<void> {
  await call('/api/inbox/read', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(target),
  })
}

export async function removeInboxItem(id: string): Promise<void> {
  await call(`/api/inbox/${id}`, { method: 'DELETE' })
}

/** Where a click on the item goes, and the message to scroll to there. */
export function itemTarget(item: InboxItem): {
  path: string
  messageId?: string
  /** A thread to open beside the channel. */
  thread?: { id: string; parentChannelId: string }
} {
  switch (item.kind) {
    case 'mention':
    case 'reply': {
      const d = item.data
      // A thread's message: its text channel, with the thread open beside it.
      if (d.parentChannelId) {
        return {
          path: `/app/servers/${d.serverId}/channels/${d.parentChannelId}`,
          messageId: d.messageId,
          thread: { id: d.channelId, parentChannelId: d.parentChannelId },
        }
      }
      return { path: `/app/servers/${d.serverId}/channels/${d.channelId}`, messageId: d.messageId }
    }
    case 'reminder': {
      const d = item.data
      const path = d.scope === 'dm' || !d.serverId ? `/app/dm/${d.channelId}` : `/app/servers/${d.serverId}/channels/${d.channelId}`
      return { path, messageId: d.messageId }
    }
    case 'calendar':
      return { path: `/app/calendar?event=${item.data.eventId}` }
    case 'friend_request':
      return { path: '/app/friends?tab=pending' }
    case 'friend_accepted':
      return { path: '/app/friends' }
    case 'nudge':
      return { path: '/app/dm' }
    // The server: its Plan page is in its settings.
    case 'billing':
      return { path: `/app/servers/${item.data.serverId}` }
  }
}

const BILLING_KEYS: Record<BillingData['notice'], string> = {
  payment_failed: 'inbox.billing.paymentFailed',
  trial_ending: 'inbox.billing.trialEnding',
  back_to_free: 'inbox.billing.backToFree',
  supporter_ended: 'inbox.billing.supporterEnded',
  seats_kept: 'inbox.billing.seatsKept',
}

const CALENDAR_KEYS: Record<CalendarNotice, string> = {
  added: 'calendar.notice.added',
  invited: 'calendar.notice.invited',
  canceled: 'calendar.notice.canceled',
  tomorrow: 'calendar.notice.tomorrow',
  soon: 'calendar.notice.soon',
  accepted: 'calendar.notice.accepted',
  refused: 'calendar.notice.refused',
  back: 'calendar.notice.back',
  declined: 'calendar.notice.declined',
}

/** What a row says: its title line, and the line under it (the message, the event). */
export function itemText(item: InboxItem, t: TFunction): { title: string; body: string; place?: string } {
  const someone = t('notif.someone')
  switch (item.kind) {
    case 'mention':
    case 'reply': {
      const d = item.data
      const key = item.kind === 'reply' ? 'inbox.reply' : d.everyone ? 'inbox.mentionEveryone' : 'inbox.mention'
      return {
        title: t(key, { name: d.authorName || someone, channel: d.channelName || t('notif.channel') }),
        body: d.preview || t('inbox.attachment'),
        place: d.serverName ?? undefined,
      }
    }
    case 'reminder': {
      const d = item.data
      return {
        title: d.authorName ? t('inbox.reminderFrom', { name: d.authorName }) : t('notif.reminderTitle'),
        body: d.preview || t('inbox.attachment'),
      }
    }
    case 'calendar': {
      const d = item.data
      return {
        title: t(CALENDAR_KEYS[d.notice] ?? 'calendar.notice.added', { name: d.by || t('notif.aFriend'), title: d.title }),
        body: `${d.title} · ${formatWhen(d.startsAt, dateLocale())}`,
        place: d.serverName ?? undefined,
      }
    }
    case 'friend_request':
      return { title: t('notif.friendRequestFrom', { name: item.data.fromName || someone }), body: '' }
    case 'friend_accepted':
      return { title: t('inbox.friendAccepted', { name: item.data.fromName || someone }), body: '' }
    case 'nudge':
      return { title: t('notif.nudged', { name: item.data.fromName || t('notif.aFriend') }), body: '' }
    case 'billing': {
      // A notice this app doesn't know yet reads as the plainest one.
      const key = BILLING_KEYS[item.data.notice] ?? BILLING_KEYS.back_to_free
      // Who pays or paid (supporters), and how many seats: only some notices name them.
      const about = { server: item.data.serverName || t('notif.server'), name: item.data.name || t('billing.someone'), seats: item.data.seats ?? 0 }
      return { title: t(key, about), body: t(`${key}Body`, about) }
    }
  }
}

/** The face on a row: the person behind it, when there is one. */
export function itemAvatar(item: InboxItem): { name: string | null; url: string | null } | null {
  switch (item.kind) {
    case 'mention':
    case 'reply':
      return { name: item.data.authorName ?? null, url: item.data.authorAvatar ?? null }
    case 'friend_request':
    case 'friend_accepted':
    case 'nudge':
      return { name: item.data.fromName, url: item.data.fromAvatar }
    default:
      return null
  }
}
