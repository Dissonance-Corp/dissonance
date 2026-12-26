/**
 * The calendar (backend `Dissonance.Calendar`): events that come from date polls, and events
 * made in the calendar itself. When a poll whose options are moments ends, the most voted one
 * goes into the calendar of everyone who voted for it and of its author. An event made in the
 * calendar is in its author's at once, and an invite in the calendar of each person invited
 * (`pending`) until they accept or refuse it. It can invite a whole server too (`invitedServer`):
 * each member has it as an invite, with no attendee row until they answer. Pure helpers here; the state is
 * `stores/calendarStore`.
 */

export interface CalendarAttendee {
  id: string
  name: string | null
  avatarUrl?: string | null
  /** Took it out of their calendar ("não vou mais"), or refused the invite. */
  declined: boolean
  declinedAt?: string | null
  /** Invited and not answered yet. */
  pending?: boolean
}

/** The server an event invites whole (`invitedServer`). */
export interface InvitedServer {
  id: string
  name: string
  iconUrl?: string | null
  /** How many people are in it now (the author included). */
  members: number
}

export interface CalendarEvent {
  id: string
  /** "poll": a date poll's winner; "own": made in the calendar (no poll, no place). */
  kind?: 'poll' | 'own'
  /** Empty for an event made in the calendar. */
  pollId: string
  optionId: string | null
  /** The poll's question ("Raid de sábado"), or the event's name. */
  title: string
  /** The winning option as written ("Sábado, 21/11 às 18:00"); empty for an own event. */
  optionText: string
  /** What an own event is about (its author wrote it). */
  description?: string | null
  startsAt: string
  scope: 'channel' | 'dm' | 'personal'
  channelId: string
  serverId: string | null
  serverName: string | null
  channelName: string | null
  authorId: string
  authorName: string | null
  attendees: CalendarAttendee[]
  /** Everyone in this server is invited; a member without an attendee row hasn't answered. */
  invitedServer?: InvitedServer | null
  /** Only on `calendar_event`: I silenced that server's events, so nothing is said about it. */
  quiet?: boolean
  insertedAt: string
  updatedAt: string
}

/** After its start, an event shows as "happening now" this long (events have no end). */
export const HAPPENING_MS = 2 * 60 * 60 * 1000

/** "2026-11-21" in this computer's time zone: the day a moment falls on here. */
export function dayKey(date: Date): string {
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${date.getFullYear()}-${m}-${d}`
}

/** The language's first day of the week: Monday in most of Europe, Sunday elsewhere. */
export function weekStart(locale: string): 0 | 1 {
  return /^(de|es|ru|fr|it|pt-PT)/.test(locale) ? 1 : 0
}

/** The 6 weeks (42 days) shown for a month, from the first week's start. */
export function monthGrid(year: number, month: number, firstDay: 0 | 1): Date[] {
  const first = new Date(year, month, 1)
  const offset = (first.getDay() - firstDay + 7) % 7
  return Array.from({ length: 42 }, (_, i) => new Date(year, month, 1 - offset + i))
}

/** The people going (not those who took it out, nor those who haven't answered an invite). */
export function going(event: CalendarEvent): CalendarAttendee[] {
  return event.attendees.filter((a) => !a.declined && !a.pending)
}

/** Invited and not answered yet. */
export function awaiting(event: CalendarEvent): CalendarAttendee[] {
  return event.attendees.filter((a) => !a.declined && a.pending)
}

/** Made in the calendar (not from a poll): nothing to open, no place. */
export function isOwn(event: CalendarEvent): boolean {
  return event.kind === 'own' || !event.pollId
}

/** I was invited to it (by name, or with my server) and haven't answered. */
export function invitedMe(event: CalendarEvent, myId: string | undefined): boolean {
  if (!myId) return false
  const mine = event.attendees.find((a) => a.id === myId)
  if (mine) return !!mine.pending && !mine.declined
  // With the server: in my calendar only while I'm in it, so no row means no answer yet.
  return !!event.invitedServer && event.authorId !== myId
}

/**
 * Of the invited server, how many haven't answered: its members less those who did (a row)
 * and the author. Only an estimate once people leave the server: never below zero.
 */
export function serverAwaiting(event: CalendarEvent): number {
  if (!event.invitedServer) return 0
  const answered = new Set(event.attendees.filter((a) => !a.pending).map((a) => a.id))
  answered.add(event.authorId)
  return Math.max(0, event.invitedServer.members - answered.size)
}

/**
 * The moment a new event starts when made from a day picked in the month: that day at 20:00,
 * or (today, already past 20:00) the next round hour; an hour ahead when nothing is picked.
 */
export function defaultStart(day: string | null, now: Date = new Date()): Date {
  const soon = new Date(now)
  soon.setHours(soon.getHours() + 1, 0, 0, 0)
  if (!day) return soon
  const [y, m, d] = day.split('-').map(Number)
  const at = new Date(y, m - 1, d, 20, 0, 0, 0)
  return at.getTime() > now.getTime() ? at : dayKey(soon) === day ? soon : at
}

export type EventPhase = 'upcoming' | 'now' | 'past'

export function phase(event: CalendarEvent, now: number = Date.now()): EventPhase {
  const at = Date.parse(event.startsAt)
  if (now < at) return 'upcoming'
  return now < at + HAPPENING_MS ? 'now' : 'past'
}

/** Events by the day they fall on here, each day soonest first. */
export function byDay(events: CalendarEvent[]): Map<string, CalendarEvent[]> {
  const days = new Map<string, CalendarEvent[]>()
  for (const e of [...events].sort((a, b) => Date.parse(a.startsAt) - Date.parse(b.startsAt))) {
    const key = dayKey(new Date(e.startsAt))
    days.set(key, [...(days.get(key) ?? []), e])
  }
  return days
}

/** The next event still to come (or happening now), if any. */
export function nextEvent(events: CalendarEvent[], now: number = Date.now()): CalendarEvent | null {
  return (
    [...events]
      .filter((e) => phase(e, now) !== 'past')
      .sort((a, b) => Date.parse(a.startsAt) - Date.parse(b.startsAt))[0] ?? null
  )
}

/**
 * "em 12 minutos", "amanhã", "em 3 dias", "há 2 dias" (the language's own words, from
 * `Intl.RelativeTimeFormat`); null while it is happening.
 */
export function relative(startsAt: string, locale: string, now: number = Date.now()): string | null {
  const at = Date.parse(startsAt)
  const diff = at - now
  if (diff <= 0 && -diff < HAPPENING_MS) return null
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' })
  const minutes = Math.round(diff / 60000)
  if (Math.abs(minutes) < 60) return rtf.format(minutes, 'minute')
  const hours = Math.round(diff / 3600000)
  // Within the same or the next day: hours read better than "today"/"tomorrow" until 6 h.
  if (Math.abs(hours) < 6) return rtf.format(hours, 'hour')
  const today = new Date(now)
  today.setHours(0, 0, 0, 0)
  const day = new Date(at)
  day.setHours(0, 0, 0, 0)
  const days = Math.round((day.getTime() - today.getTime()) / 86400000)
  if (Math.abs(days) < 7) return rtf.format(days, 'day')
  return rtf.format(Math.round(days / 7), 'week')
}

/**
 * What is new since I last opened the calendar: events that came in, and (for my own events)
 * people who took them out. Drives the dot on the calendar's key.
 */
export function newsCount(events: CalendarEvent[], myId: string | undefined, lastSeen: string | null): number {
  if (!myId) return 0
  const since = lastSeen ? Date.parse(lastSeen) : 0
  let n = 0
  for (const e of events) {
    if (Date.parse(e.insertedAt) > since && e.authorId !== myId) n += 1
    if (e.authorId === myId) {
      n += e.attendees.filter((a) => a.declined && a.declinedAt && Date.parse(a.declinedAt) > since).length
    }
  }
  return n
}

/** "#raid · Gaming Night", or nothing for a conversation or an own event (the app names those). */
export function placeLabel(event: CalendarEvent): string | null {
  if (event.scope !== 'channel' || !event.channelName) return null
  return event.serverName ? `#${event.channelName} · ${event.serverName}` : `#${event.channelName}`
}

/** Where the poll that made the event lives in the app. */
export function pollPath(event: Pick<CalendarEvent, 'scope' | 'serverId' | 'channelId'>): string {
  return event.scope === 'channel' && event.serverId
    ? `/app/servers/${event.serverId}/channels/${event.channelId}`
    : `/app/dm/${event.channelId}`
}

/**
 * The next time a weekday comes (0 = Sunday), at `hour:minute`, from `now`: "Sábado 18:00" in a
 * new poll is the coming Saturday (today if it's still ahead).
 */
export function nextWeekday(weekday: number, hour: number, minute: number, now: Date = new Date()): Date {
  const d = new Date(now)
  d.setHours(hour, minute, 0, 0)
  const ahead = (weekday - now.getDay() + 7) % 7
  d.setDate(d.getDate() + ahead)
  if (d.getTime() <= now.getTime()) d.setDate(d.getDate() + 7)
  return d
}

/** Today (or tomorrow: `days`) at `hour:minute`. */
export function dayAt(days: number, hour: number, minute: number, now: Date = new Date()): Date {
  const d = new Date(now)
  d.setDate(d.getDate() + days)
  d.setHours(hour, minute, 0, 0)
  return d
}

/** A `<input type="datetime-local">` value for a moment, in this computer's time zone. */
export function toLocalInput(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${dayKey(date)}T${pad(date.getHours())}:${pad(date.getMinutes())}`
}

/** "sáb., 21 de nov. · 18:00": when an event is, in the reader's language and time zone. */
export function formatWhen(startsAt: string, locale: string): string {
  const at = new Date(startsAt)
  const day = at.toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'short' })
  const time = at.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
  return `${day} · ${time}`
}

/** "18:00" */
export function formatTime(startsAt: string, locale: string): string {
  return new Date(startsAt).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
}
