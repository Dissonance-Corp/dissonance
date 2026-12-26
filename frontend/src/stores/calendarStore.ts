import { create } from 'zustand'
import i18n from '@/i18n'
import { toast } from '@/stores/toastStore'
import type { CalendarEvent } from '@/lib/calendar'

/** Someone I can invite to an event (`GET /api/calendar/people`). */
export interface InvitablePerson {
  id: string
  displayName: string | null
  username: string | null
  avatarUrl: string | null
  /** A friend (else someone from a server we share). */
  friend: boolean
}

/** A server I can invite whole (`GET /api/calendar/servers`): I own or manage it. */
export interface InvitableServer {
  id: string
  name: string
  iconUrl: string | null
  members: number
}

/** A new event of mine (`POST /api/calendar`). */
export interface NewEvent {
  title: string
  startsAt: string
  description?: string
  invitees: string[]
  /** All of this server is invited. */
  server?: string
}

/** Why the server refused a new event: the field it names, or someone I can't invite. */
export type CreateProblem = 'title' | 'description' | 'starts_at' | 'invitees' | 'not_invitable' | 'failed'

/**
 * My calendar (`GET /api/calendar`), kept up to date by `calendar_event` /
 * `calendar_event_removed` on `user:<id>` (`useUserNotifications`).
 */
interface CalendarState {
  events: Record<string, CalendarEvent>
  loaded: boolean
  /** When I last opened the calendar: what came after is "new" (the dot on its key). */
  lastSeen: string | null
  /** Events I just put back myself ("Desfazer"): coming back over the socket, they aren't news. */
  rejoining: Record<string, true>
  load: () => Promise<void>
  put: (event: CalendarEvent) => void
  remove: (id: string) => void
  markSeen: () => void
  /** "Não vou mais": out of my calendar; the poll's author is told. */
  decline: (id: string) => Promise<boolean>
  /** Back in it (undo). */
  attend: (id: string) => Promise<boolean>
  /** The author calls it off for everyone. */
  cancel: (id: string) => Promise<boolean>
  /** A new event of mine, with its invites: the event, or what was wrong. */
  create: (event: NewEvent) => Promise<{ event: CalendarEvent } | { problem: CreateProblem }>
  /** I accept an invite (the author is told). Refusing is `decline`. */
  accept: (id: string) => Promise<boolean>
  /** Who I can invite whose name has `query` in it. */
  searchPeople: (query: string) => Promise<InvitablePerson[]>
  /** The servers I can invite whole. */
  invitableServers: () => Promise<InvitableServer[]>
}

const SEEN_KEY = 'dissonance-calendar-seen'

function readSeen(): string | null {
  try {
    return localStorage.getItem(SEEN_KEY)
  } catch {
    return null
  }
}

async function call(path: string, method: 'GET' | 'POST' | 'DELETE', payload?: unknown) {
  try {
    const res = await fetch(path, {
      method,
      credentials: 'include',
      ...(payload === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload) }),
    })
    const body = res.status === 204 ? null : await res.json().catch(() => null)
    return { ok: res.ok, status: res.status, body }
  } catch {
    return { ok: false, status: 0, body: null }
  }
}

export const useCalendarStore = create<CalendarState>((set, get) => ({
  events: {},
  loaded: false,
  lastSeen: readSeen(),
  rejoining: {},

  load: async () => {
    const r = await call('/api/calendar', 'GET')
    if (!r.ok) return
    const list = ((r.body as { events?: CalendarEvent[] })?.events ?? []) as CalendarEvent[]
    set({ events: Object.fromEntries(list.map((e) => [e.id, e])), loaded: true })
  },

  put: (event) => set((s) => ({ events: { ...s.events, [event.id]: event } })),

  remove: (id) =>
    set((s) => {
      const { [id]: _gone, ...events } = s.events
      return { events }
    }),

  markSeen: () => {
    const now = new Date().toISOString()
    try {
      localStorage.setItem(SEEN_KEY, now)
    } catch {
      // Private mode: the dot clears for this session.
    }
    set({ lastSeen: now })
  },

  decline: async (id) => {
    const before = get().events[id]
    get().remove(id)
    const r = await call(`/api/calendar/${id}/decline`, 'POST')
    if (!r.ok && r.status !== 409) {
      if (before) get().put(before)
      toast.error(i18n.t('calendar.error.decline'))
      return false
    }
    return true
  },

  attend: async (id) => {
    set((s) => ({ rejoining: { ...s.rejoining, [id]: true } }))
    const r = await call(`/api/calendar/${id}/attend`, 'POST')
    window.setTimeout(() => set((s) => {
      const { [id]: _done, ...rejoining } = s.rejoining
      return { rejoining }
    }), 5000)
    const event = (r.body as { event?: CalendarEvent } | null)?.event
    if (r.ok && event) {
      get().put(event)
      return true
    }
    if (r.status !== 409) toast.error(i18n.t('calendar.error.attend'))
    return false
  },

  cancel: async (id) => {
    const r = await call(`/api/calendar/${id}`, 'DELETE')
    if (!r.ok) {
      toast.error(i18n.t('calendar.error.cancel'))
      return false
    }
    get().remove(id)
    return true
  },

  create: async (event) => {
    const r = await call('/api/calendar', 'POST', event)
    const created = (r.body as { event?: CalendarEvent } | null)?.event
    if (r.ok && created) {
      get().put(created)
      return { event: created }
    }
    const body = r.body as { error?: string; field?: string } | null
    const problem = body?.error === 'not_invitable' ? 'not_invitable' : (body?.field as CreateProblem | undefined)
    return { problem: problem ?? 'failed' }
  },

  accept: async (id) => {
    const r = await call(`/api/calendar/${id}/accept`, 'POST')
    const event = (r.body as { event?: CalendarEvent } | null)?.event
    if (r.ok && event) {
      get().put(event)
      return true
    }
    if (r.status !== 409) toast.error(i18n.t('calendar.error.accept'))
    return false
  },

  searchPeople: async (query) => {
    const r = await call(`/api/calendar/people?q=${encodeURIComponent(query)}`, 'GET')
    return r.ok ? ((r.body as { people?: InvitablePerson[] } | null)?.people ?? []) : []
  },

  invitableServers: async () => {
    const r = await call('/api/calendar/servers', 'GET')
    return r.ok ? ((r.body as { servers?: InvitableServer[] } | null)?.servers ?? []) : []
  },
}))
