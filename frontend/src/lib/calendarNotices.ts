import i18n, { dateLocale } from '@/i18n'
import { useCalendarStore } from '@/stores/calendarStore'
import { toast } from '@/stores/toastStore'
import { playSound } from '@/lib/soundEffects'
import { formatWhen, invitedMe, type CalendarEvent } from '@/lib/calendar'

/**
 * What the calendar's socket events (`user:<id>`) show: a toast with a key to the event, a
 * system notification while the window is hidden, and a sound for what is about to start.
 */

type Go = (path: string) => void

function systemNotice(title: string, body: string, tag: string) {
  if (typeof window === 'undefined' || !('Notification' in window)) return
  if (Notification.permission !== 'granted' || !document.hidden) return
  new Notification(title, { body, tag })
}

function when(event: CalendarEvent) {
  return formatWhen(event.startsAt, dateLocale())
}

function seeIt(go: Go, event: CalendarEvent) {
  return { label: i18n.t('calendar.notice.see'), onClick: () => go(`/app/calendar?event=${event.id}`) }
}

/**
 * An event came in or changed. New in my calendar: a word about it (not for its author, who
 * closed the poll or made it); an invite says who sent it.
 */
export function onCalendarEvent(event: CalendarEvent, myId: string | undefined, go: Go) {
  const store = useCalendarStore.getState()
  const isNew = !store.events[event.id] && !store.rejoining[event.id]
  store.put(event)
  if (!isNew || event.authorId === myId || event.quiet) return
  const title = invitedMe(event, myId)
    ? i18n.t('calendar.notice.invited', { name: event.authorName || i18n.t('notif.aFriend'), title: event.title })
    : i18n.t('calendar.notice.added', { title: event.title })
  toast.withAction('success', title, when(event), seeIt(go, event))
  systemNotice(title, when(event), `calendar:${event.id}`)
}

export function onCalendarEventRemoved(payload: { id?: string }) {
  if (payload?.id) useCalendarStore.getState().remove(payload.id)
}

/**
 * For me: someone took my event out of their calendar or came back, accepted or refused my
 * invite; or it was canceled.
 */
export function onCalendarNotice(
  payload: { kind?: string; event?: CalendarEvent; by?: string | null },
  go: Go
) {
  const event = payload?.event
  if (!event) return
  const name = payload.by || i18n.t('notif.aFriend')
  const keys: Record<string, string> = {
    canceled: 'calendar.notice.canceled',
    back: 'calendar.notice.back',
    accepted: 'calendar.notice.accepted',
    refused: 'calendar.notice.refused',
  }
  const key = keys[payload.kind ?? ''] ?? 'calendar.notice.declined'
  const title = i18n.t(key, { name, title: event.title })
  const body = `${event.title} · ${when(event)}`
  const good = payload.kind === 'back' || payload.kind === 'accepted'
  if (payload.kind === 'canceled') toast.warning(title, body)
  else toast.withAction(good ? 'success' : 'warning', title, body, seeIt(go, event))
  systemNotice(title, body, `calendar:${event.id}:${payload.kind}`)
}

/** The event is near: a day before, or right before (with a sound). */
export function onCalendarReminder(payload: { lead?: string; event?: CalendarEvent }, go: Go) {
  const event = payload?.event
  if (!event) return
  const title = i18n.t(payload.lead === 'day' ? 'calendar.notice.tomorrow' : 'calendar.notice.soon', { title: event.title })
  toast.withAction('info', title, when(event), seeIt(go, event))
  if (payload.lead !== 'day') playSound('message')
  systemNotice(title, when(event), `calendar:${event.id}:${payload.lead}`)
}
