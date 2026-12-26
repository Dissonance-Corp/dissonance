import { useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate, useSearchParams } from 'react-router-dom'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import {
  BarChart3,
  BellRing,
  CalendarCheck,
  CalendarDays,
  CalendarPlus,
  CalendarX,
  Check,
  ChevronLeft,
  ChevronRight,
  Clock,
  Hash,
  Mail,
  Menu,
  MessageCircle,
  Plus,
  UserX,
  Users,
  X,
} from 'lucide-react'
import { dateLocale } from '@/i18n'
import { useAuth } from '@/hooks/useAuth'
import { useConversations } from '@/hooks/useConversations'
import { conversationTitle } from '@/lib/groupDm'
import { useUIStore } from '@/stores/uiStore'
import { useCalendarStore } from '@/stores/calendarStore'
import { usePollStore } from '@/stores/pollStore'
import { toast } from '@/stores/toastStore'
import { CreateEventModal } from '@/components/calendar/CreateEventModal'
import {
  awaiting,
  byDay,
  dayKey,
  formatTime,
  going,
  invitedMe,
  isOwn,
  monthGrid,
  nextEvent,
  phase,
  placeLabel,
  pollPath,
  relative,
  serverAwaiting,
  weekStart,
  type CalendarEvent,
} from '@/lib/calendar'

/** Ticks twice a minute: the countdowns and "happening now" follow the clock. */
function useNow() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000)
    return () => window.clearInterval(timer)
  }, [])
  return now
}

function People({ event, max = 4, ring = 'ring-bg-secondary' }: { event: CalendarEvent; max?: number; ring?: string }) {
  const people = going(event)
  const shown = people.slice(0, max)
  return (
    <div className="flex items-center -space-x-1.5" aria-hidden>
      {shown.map((p) => (
        <Avatar.Root
          key={p.id}
          title={p.name ?? ''}
          className={`w-6 h-6 rounded-full overflow-hidden ring-2 ${ring} bg-brand flex items-center justify-center`}
        >
          <PersonImage src={p.avatarUrl ?? undefined} alt="" className="w-full h-full object-cover" />
          <Avatar.Fallback className="text-[10px] font-bold text-white">{(p.name ?? '?')[0]?.toUpperCase()}</Avatar.Fallback>
        </Avatar.Root>
      ))}
      {people.length > max && (
        <span className={`w-6 h-6 rounded-full ring-2 ${ring} bg-bg-surface text-[10px] font-bold text-text-secondary flex items-center justify-center`}>
          +{people.length - max}
        </span>
      )}
    </div>
  )
}

/**
 * Where the event's poll is: "#raid · Gaming Night", or the conversation's name; for an event
 * made in the calendar, who made it.
 */
function usePlace(event: CalendarEvent) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const { data: conversations } = useConversations()
  if (isOwn(event)) {
    const by = event.authorId === currentUser?.id ? t('calendar.createdByYou') : t('calendar.createdBy', { name: event.authorName ?? '' })
    return event.invitedServer ? `${by} · ${t('calendar.wholeServer', { name: event.invitedServer.name })}` : by
  }
  if (event.scope === 'channel') return placeLabel(event) ?? t('calendar.someChannel')
  const conv = conversations?.find((c) => c.id === event.channelId)
  return conv ? t('calendar.inConversation', { name: conversationTitle(conv, currentUser?.id) }) : t('calendar.someConversation')
}

/** The icon before where an event is: a channel, a conversation, or the calendar itself. */
function PlaceIcon({ event }: { event: CalendarEvent }) {
  if (isOwn(event)) return <CalendarDays size={12} className="shrink-0" />
  return event.scope === 'channel' ? <Hash size={12} className="shrink-0" /> : <MessageCircle size={12} className="shrink-0" />
}

/** "Seu evento" / "Sua enquete" beside one of mine; "Convite" beside an invite I haven't answered. */
function OwnerPill({ event, mine, invite, className = '' }: { event: CalendarEvent; mine: boolean; invite: boolean; className?: string }) {
  const { t } = useTranslation()
  if (invite) {
    return (
      <span className={`shrink-0 inline-flex items-center gap-1 rounded-full bg-brand/15 px-2 py-0.5 text-[10px] font-bold text-text-brand ${className}`}>
        <Mail size={10} />
        {t('calendar.invite')}
      </span>
    )
  }
  if (!mine) return null
  return (
    <span className={`shrink-0 rounded-full bg-bg-surface px-2 py-0.5 text-[10px] font-bold text-text-secondary ${className}`}>
      {t(isOwn(event) ? 'calendar.yoursEvent' : 'calendar.yours')}
    </span>
  )
}

/** "Aceitar" / "Recusar" for an invite of mine. */
function InviteAnswer({ event, small = false }: { event: CalendarEvent; small?: boolean }) {
  const { t } = useTranslation()
  const { decline } = useEventActions(event)
  async function accept() {
    if (await useCalendarStore.getState().accept(event.id)) toast.success(t('calendar.accepted', { title: event.title }))
  }
  const h = small ? 'h-8 px-2.5' : 'h-9 px-3'
  return (
    <div className="flex shrink-0 items-center gap-1.5" data-testid="calendar-invite">
      <button
        type="button"
        onClick={() => void decline()}
        className={`${h} rounded-lg text-xs font-semibold text-text-danger hover:bg-danger/10 flex items-center gap-1.5 transition-colors cursor-pointer`}
      >
        <X size={14} />
        {t('calendar.refuse')}
      </button>
      <button
        type="button"
        onClick={() => void accept()}
        className={`${h} rounded-lg bg-brand hover:bg-brand-hover text-white text-xs font-bold flex items-center gap-1.5 transition-colors cursor-pointer`}
      >
        <Check size={14} />
        {t('calendar.accept')}
      </button>
    </div>
  )
}

/** Under one of my events: who hasn't answered, and who isn't going. */
function Answers({ event, className = '' }: { event: CalendarEvent; className?: string }) {
  const { t } = useTranslation()
  const declined = event.attendees.filter((a) => a.declined)
  const waiting = awaiting(event)
  const fromServer = serverAwaiting(event)
  if (!declined.length && !waiting.length && !fromServer) return null
  return (
    <span className={`flex flex-col gap-1 text-xs ${className}`}>
      {waiting.length > 0 && (
        <span className="flex items-start gap-1.5 text-text-warning">
          <Clock size={13} className="mt-px shrink-0" />
          <span>{t('calendar.waiting', { names: waiting.map((a) => a.name).join(', ') })}</span>
        </span>
      )}
      {fromServer > 0 && event.invitedServer && (
        <span className="flex items-start gap-1.5 text-text-warning" data-testid="calendar-server-waiting">
          <Clock size={13} className="mt-px shrink-0" />
          <span>{t('calendar.serverWaiting', { n: fromServer, name: event.invitedServer.name })}</span>
        </span>
      )}
      {declined.length > 0 && (
        <span className="flex items-start gap-1.5 text-text-danger">
          <UserX size={13} className="mt-px shrink-0" />
          <span>{t(isOwn(event) ? 'calendar.refusedBy' : 'calendar.notGoing', { names: declined.map((d) => d.name).join(', ') })}</span>
        </span>
      )}
    </span>
  )
}

/** What one event offers: open its poll, leave it (or, mine, call it off after a yes). */
function useEventActions(event: CalendarEvent) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [confirmCancel, setConfirmCancel] = useState(false)

  function openPoll() {
    if (isOwn(event)) return
    navigate(pollPath(event))
    void usePollStore.getState().loadPoll(event.pollId)
    usePollStore.getState().openPollDetails(event.pollId)
  }

  async function decline() {
    const ok = await useCalendarStore.getState().decline(event.id)
    if (!ok) return
    toast.withAction('info', t('calendar.declined', { title: event.title }), t('calendar.declinedHint', { name: event.authorName ?? '' }), {
      label: t('calendar.undo'),
      onClick: () => void useCalendarStore.getState().attend(event.id),
    })
  }

  return { openPoll, decline, confirmCancel, setConfirmCancel }
}

/** "Avisar 3 pessoas? [Cancelar para todos] [Voltar]" under an event of mine. */
function CancelConfirm({ event, onBack }: { event: CalendarEvent; onBack: () => void }) {
  const { t } = useTranslation()
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-text-secondary">
      <span>{t('calendar.cancelConfirm', { count: going(event).length - 1 })}</span>
      <button
        type="button"
        onClick={() => void useCalendarStore.getState().cancel(event.id)}
        className="h-8 px-3 rounded-lg bg-danger hover:bg-danger-hover text-white text-xs font-bold transition-colors cursor-pointer"
      >
        {t('calendar.cancelYes')}
      </button>
      <button
        type="button"
        onClick={onBack}
        className="h-8 px-3 rounded-lg hover:bg-bg-surface text-xs font-semibold text-text-secondary transition-colors cursor-pointer"
      >
        {t('common.back')}
      </button>
    </div>
  )
}

function useScrollTo(highlight: boolean) {
  const ref = useRef<HTMLElement>(null)
  useEffect(() => {
    if (highlight) ref.current?.scrollIntoView({ block: 'center', behavior: 'smooth' })
  }, [highlight])
  return ref
}

function LiveBadge() {
  const { t } = useTranslation()
  return (
    <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-success/15 px-2 py-0.5 text-[10px] font-bold text-text-success">
      <span className="w-1.5 h-1.5 rounded-full bg-success animate-pulse" />
      {t('calendar.happening')}
    </span>
  )
}

/** The next event, on top: when it starts in big letters, who's going and the poll's key. */
function NextCard({ event, now, highlight }: { event: CalendarEvent; now: number; highlight: boolean }) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const locale = dateLocale()
  const place = usePlace(event)
  const { openPoll, decline, confirmCancel, setConfirmCancel } = useEventActions(event)
  const ref = useScrollTo(highlight)
  const mine = event.authorId === currentUser?.id
  const invite = invitedMe(event, currentUser?.id)
  const own = isOwn(event)
  const live = phase(event, now) === 'now'
  const rel = relative(event.startsAt, locale, now)
  const at = new Date(event.startsAt)
  const count = going(event).length

  return (
    <article
      ref={ref}
      id={`event-${event.id}`}
      data-testid="calendar-event"
      aria-label={t('calendar.next')}
      className={`rounded-2xl border border-brand/40 bg-brand/10 p-4 sm:p-5 ${highlight ? 'ring-2 ring-brand shadow-lg' : ''}`}
    >
      <div className="flex items-center justify-between gap-3">
        <span className="text-[11px] font-extrabold uppercase tracking-wider text-text-brand">{t('calendar.next')}</span>
        {live ? <LiveBadge /> : rel && <span className="text-xs font-bold text-text-brand first-letter:uppercase">{t('calendar.startsIn', { when: rel })}</span>}
      </div>

      <div className="mt-3 flex items-start gap-4">
        <div className="shrink-0 w-16 rounded-xl bg-brand text-white text-center py-2" aria-hidden>
          <div className="text-[10px] font-bold uppercase tracking-wider text-white/80">
            {at.toLocaleDateString(locale, { weekday: 'short' }).replace('.', '')}
          </div>
          <div className="text-2xl font-extrabold leading-tight tabular-nums">{at.getDate()}</div>
          <div className="text-[11px] font-semibold tabular-nums text-white/90">{formatTime(event.startsAt, locale)}</div>
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <h2 className="min-w-0 text-lg font-extrabold leading-snug text-text-primary break-words">{event.title}</h2>
            <OwnerPill event={event} mine={mine} invite={invite} />
          </div>
          <p className="mt-0.5 text-sm text-text-secondary first-letter:uppercase">
            {at.toLocaleDateString(locale, { weekday: 'long', day: 'numeric', month: 'long' })} · {formatTime(event.startsAt, locale)}
          </p>
          <p className="mt-1 flex items-center gap-1 text-xs text-text-muted min-w-0">
            <PlaceIcon event={event} />
            <span className="truncate">{place}</span>
          </p>
          {own && event.description && (
            <p className="mt-2 text-sm text-text-secondary whitespace-pre-line break-words">{event.description}</p>
          )}
        </div>
      </div>

      {mine && <Answers event={event} className="mt-3" />}

      <div className="mt-4 flex flex-wrap items-center gap-x-3 gap-y-3">
        <div className="flex items-center gap-2">
          <People event={event} ring="ring-bg-secondary" />
          <span className="text-xs font-semibold text-text-secondary">{t('calendar.going', { count })}</span>
        </div>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          {invite && !live && <InviteAnswer event={event} />}
          {!invite && !confirmCancel && !live && (
            <button
              type="button"
              onClick={() => (mine ? setConfirmCancel(true) : void decline())}
              data-testid="calendar-decline"
              className="h-9 px-3 rounded-lg text-xs font-semibold text-text-danger hover:bg-danger/10 flex items-center gap-1.5 transition-colors cursor-pointer"
            >
              <CalendarX size={14} />
              {t(mine ? 'calendar.cancel' : 'calendar.decline')}
            </button>
          )}
          {!own && (
            <button
              type="button"
              onClick={openPoll}
              className="h-9 px-4 rounded-lg bg-brand hover:bg-brand-hover text-white text-sm font-bold flex items-center gap-1.5 transition-colors cursor-pointer"
            >
              <BarChart3 size={15} />
              {t('calendar.openPoll')}
            </button>
          )}
        </div>
      </div>
      {confirmCancel && (
        <div className="mt-3 flex justify-end">
          <CancelConfirm event={event} onBack={() => setConfirmCancel(false)} />
        </div>
      )}
    </article>
  )
}

/**
 * One event in a day's list: the time, what and where, who's going. The row opens its poll;
 * leaving it (or calling it off, mine) is the small key at the end.
 */
function EventRow({ event, now, highlight }: { event: CalendarEvent; now: number; highlight: boolean }) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const locale = dateLocale()
  const place = usePlace(event)
  const { openPoll, decline, confirmCancel, setConfirmCancel } = useEventActions(event)
  const ref = useScrollTo(highlight)
  const mine = event.authorId === currentUser?.id
  const invite = invitedMe(event, currentUser?.id)
  const own = isOwn(event)
  const state = phase(event, now)
  const count = going(event).length
  const leave = t(mine ? 'calendar.cancel' : 'calendar.decline')

  return (
    <article
      ref={ref}
      id={`event-${event.id}`}
      data-testid="calendar-event"
      className={`group transition-colors ${highlight ? 'bg-brand/10 shadow-[inset_3px_0_0_var(--color-brand)]' : ''}`}
    >
      <div className="flex items-center gap-1 pr-2 hover:bg-bg-surface/50 transition-colors">
        {/* The row opens the poll; an event made in the calendar has none (its description is the tip). */}
        <button
          type="button"
          onClick={own ? undefined : openPoll}
          title={own ? (event.description ?? undefined) : t('calendar.openPoll')}
          className={`min-w-0 flex-1 flex items-center gap-3 py-3 pl-4 pr-2 text-left focus-visible:outline-2 focus-visible:outline-brand ${own ? 'cursor-default' : 'cursor-pointer'}`}
        >
          <span className={`w-12 shrink-0 text-sm font-extrabold tabular-nums ${state === 'past' ? 'text-text-muted' : 'text-text-primary'}`}>
            {formatTime(event.startsAt, locale)}
          </span>
          <span className="min-w-0 flex-1">
            <span className="flex items-center gap-2 min-w-0">
              <span className={`truncate text-sm font-bold ${state === 'past' ? 'text-text-secondary' : 'text-text-primary'}`}>{event.title}</span>
              {state === 'now' && <LiveBadge />}
              <OwnerPill event={event} mine={mine} invite={invite} className={invite ? '' : 'hidden sm:inline'} />
            </span>
            <span className="mt-0.5 flex items-center gap-1 text-xs text-text-muted min-w-0">
              <PlaceIcon event={event} />
              <span className="truncate">{place}</span>
            </span>
            {mine && <Answers event={event} className="mt-1" />}
          </span>
          <span className="hidden sm:flex shrink-0 items-center gap-2" title={t('calendar.going', { count })}>
            <People event={event} max={3} />
          </span>
          <span className="sm:hidden shrink-0 text-xs font-semibold text-text-muted tabular-nums">{t('calendar.going', { count })}</span>
        </button>
        {state === 'upcoming' && invite && <InviteAnswer event={event} small />}
        {state === 'upcoming' && !invite && !confirmCancel && (
          <button
            type="button"
            onClick={() => (mine ? setConfirmCancel(true) : void decline())}
            data-testid="calendar-decline"
            aria-label={leave}
            title={leave}
            className="shrink-0 w-8 h-8 rounded-lg flex items-center justify-center text-text-muted hover:text-text-danger hover:bg-danger/10 sm:opacity-0 sm:group-hover:opacity-100 focus-visible:opacity-100 transition cursor-pointer"
          >
            <CalendarX size={16} />
          </button>
        )}
      </div>
      {confirmCancel && (
        <div className="pb-3 pl-[4.75rem] pr-4">
          <CancelConfirm event={event} onBack={() => setConfirmCancel(false)} />
        </div>
      )}
    </article>
  )
}

/** The month, small: a day's dots are its events; picking a day shows only that day. */
function Month({
  events,
  selected,
  onSelect,
  onCreate,
  now,
}: {
  events: Map<string, CalendarEvent[]>
  selected: string | null
  onSelect: (day: string | null) => void
  /** A day double-clicked: a new event on it. */
  onCreate: (day: string) => void
  now: number
}) {
  const { t } = useTranslation()
  const locale = dateLocale()
  const today = new Date(now)
  const [view, setView] = useState(() => ({ year: today.getFullYear(), month: today.getMonth() }))
  const first = weekStart(locale)
  const days = monthGrid(view.year, view.month, first)
  const todayKey = dayKey(today)
  const names = days.slice(0, 7).map((d) => d.toLocaleDateString(locale, { weekday: 'narrow' }))
  const title = new Date(view.year, view.month, 1).toLocaleDateString(locale, { month: 'long', year: 'numeric' })

  // Opening an event elsewhere in time (a link) shows its month.
  useEffect(() => {
    if (!selected) return
    const [y, m] = selected.split('-').map(Number)
    setView({ year: y, month: m - 1 })
  }, [selected])

  const step = (delta: number) =>
    setView((v) => {
      const d = new Date(v.year, v.month + delta, 1)
      return { year: d.getFullYear(), month: d.getMonth() }
    })

  return (
    <section aria-label={t('calendar.month')} className="rounded-2xl border border-line bg-bg-secondary p-3">
      <div className="flex items-center justify-between gap-2 mb-2 pl-1">
        <h2 className="text-sm font-extrabold text-text-primary first-letter:uppercase">{title}</h2>
        <div className="flex items-center gap-0.5">
          <button
            type="button"
            onClick={() => {
              setView({ year: today.getFullYear(), month: today.getMonth() })
              onSelect(null)
            }}
            className="h-7 px-2.5 rounded-md text-xs font-semibold text-text-secondary hover:text-text-primary hover:bg-bg-surface transition-colors cursor-pointer"
          >
            {t('calendar.today')}
          </button>
          <button type="button" onClick={() => step(-1)} aria-label={t('calendar.prevMonth')} title={t('calendar.prevMonth')} className="w-7 h-7 rounded-md flex items-center justify-center text-text-secondary hover:bg-bg-surface cursor-pointer">
            <ChevronLeft size={16} />
          </button>
          <button type="button" onClick={() => step(1)} aria-label={t('calendar.nextMonth')} title={t('calendar.nextMonth')} className="w-7 h-7 rounded-md flex items-center justify-center text-text-secondary hover:bg-bg-surface cursor-pointer">
            <ChevronRight size={16} />
          </button>
        </div>
      </div>
      <div className="grid grid-cols-7 text-center">
        {names.map((n, i) => (
          <div key={i} className="text-[10px] font-bold uppercase text-text-muted py-1">
            {n}
          </div>
        ))}
        {days.map((d) => {
          const key = dayKey(d)
          const list = events.get(key) ?? []
          const outside = d.getMonth() !== view.month
          const isToday = key === todayKey
          const isSelected = key === selected
          const past = key < todayKey
          return (
            <button
              key={key}
              type="button"
              onClick={() => onSelect(isSelected ? null : key)}
              onDoubleClick={() => {
                onSelect(key)
                onCreate(key)
              }}
              aria-pressed={isSelected}
              aria-label={`${d.toLocaleDateString(locale, { dateStyle: 'full' })}${list.length ? ` · ${t('calendar.eventsCount', { count: list.length })}` : ''}`}
              title={list.map((e) => `${formatTime(e.startsAt, locale)}  ${e.title}`).join('\n') || undefined}
              className={`group h-11 rounded-lg flex flex-col items-center justify-center gap-0.5 transition-colors cursor-pointer hover:bg-bg-surface ${outside ? 'opacity-40' : ''}`}
            >
              <span
                className={`w-7 h-7 rounded-full flex items-center justify-center text-xs tabular-nums transition-colors ${
                  isSelected
                    ? 'bg-brand text-white font-extrabold'
                    : isToday
                      ? 'ring-2 ring-brand text-text-brand font-extrabold'
                      : list.length
                        ? 'text-text-primary font-extrabold'
                        : past
                          ? 'text-text-muted font-medium'
                          : 'text-text-secondary font-medium'
                }`}
              >
                {d.getDate()}
              </span>
              <span className="flex h-1 items-center gap-0.5" aria-hidden>
                {list.slice(0, 3).map((e) => (
                  <span key={e.id} className={`w-1 h-1 rounded-full ${phase(e, now) === 'past' ? 'bg-text-muted' : 'bg-brand'}`} />
                ))}
              </span>
            </button>
          )
        })}
      </div>
    </section>
  )
}

function dayTitle(key: string, now: number, locale: string, t: (k: string) => string) {
  const today = dayKey(new Date(now))
  const tomorrow = new Date(now)
  tomorrow.setDate(tomorrow.getDate() + 1)
  const [y, m, d] = key.split('-').map(Number)
  const date = new Date(y, m - 1, d).toLocaleDateString(locale, { weekday: 'long', day: 'numeric', month: 'long' })
  if (key === today) return `${t('calendar.todayLabel')} · ${date}`
  if (key === dayKey(tomorrow)) return `${t('calendar.tomorrowLabel')} · ${date}`
  return date
}

/** "em 3 dias" / "há 2 semanas" beside a day's title (today and tomorrow are in the title). */
function dayDistance(key: string, now: number, locale: string): string | null {
  const [y, m, d] = key.split('-').map(Number)
  const today = new Date(now)
  today.setHours(0, 0, 0, 0)
  const days = Math.round((new Date(y, m - 1, d).getTime() - today.getTime()) / 86400000)
  if (days === 0 || days === 1) return null
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' })
  return Math.abs(days) < 7 ? rtf.format(days, 'day') : rtf.format(Math.round(days / 7), 'week')
}

/** A day: its title (and how far it is), then its events as rows in one card. */
function DayGroup({ day, events, now, linked }: { day: string; events: CalendarEvent[]; now: number; linked: string | null }) {
  const { t } = useTranslation()
  const locale = dateLocale()
  const distance = dayDistance(day, now, locale)
  return (
    <section className="space-y-2" aria-label={dayTitle(day, now, locale, t)}>
      <div className="flex items-baseline justify-between gap-2 px-1">
        <h3 className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{dayTitle(day, now, locale, t)}</h3>
        {distance && <span className="shrink-0 text-[11px] font-semibold text-text-muted">{distance}</span>}
      </div>
      <div className="rounded-2xl border border-line bg-bg-secondary divide-y divide-line overflow-hidden">
        {events.map((e) => (
          <EventRow key={e.id} event={e} now={now} highlight={e.id === linked} />
        ))}
      </div>
    </section>
  )
}

/** "+ Novo evento neste dia": dashed, under a day's events. */
function NewOnDay({ onClick }: { onClick: () => void }) {
  const { t } = useTranslation()
  return (
    <button
      type="button"
      onClick={onClick}
      data-testid="calendar-new-on-day"
      className="w-full h-11 rounded-2xl border border-dashed border-line text-sm font-semibold text-text-secondary hover:text-text-primary hover:border-brand hover:bg-bg-secondary flex items-center justify-center gap-2 transition-colors cursor-pointer"
    >
      <Plus size={16} />
      {t('calendar.newOnDay')}
    </button>
  )
}

/** "Como funciona", under the agenda: what the calendar does, a line each. */
function HowItWorks() {
  const { t } = useTranslation()
  const tips = [
    { icon: CalendarPlus, key: 'calendar.how.create' },
    { icon: Users, key: 'calendar.how.invite' },
    { icon: BarChart3, key: 'calendar.how.polls' },
    { icon: BellRing, key: 'calendar.how.remind' },
  ]
  return (
    <section data-testid="calendar-how" className="rounded-2xl border border-line bg-bg-secondary/60 p-4">
      <h2 className="flex items-center gap-2 text-[11px] font-extrabold uppercase tracking-wider text-text-secondary">
        <CalendarCheck size={14} className="text-brand" />
        {t('calendar.how.title')}
      </h2>
      <ul className="mt-3 grid gap-x-6 gap-y-2.5 sm:grid-cols-2">
        {tips.map(({ icon: Icon, key }) => (
          <li key={key} className="flex items-start gap-2.5 text-xs text-text-muted leading-relaxed">
            <span className="mt-px w-6 h-6 shrink-0 rounded-lg bg-brand/15 text-brand flex items-center justify-center">
              <Icon size={13} />
            </span>
            <span className="pt-0.5">{t(key)}</span>
          </li>
        ))}
      </ul>
    </section>
  )
}

type Tab = 'upcoming' | 'past'

/**
 * The calendar: what is coming from the polls I voted on (and the ones I made). A small month
 * on the side (a day picked there shows only that day) and the agenda: the next event on top
 * with its countdown, then the rest by day; the past ones in their own tab.
 */
export default function CalendarPage() {
  const { t } = useTranslation()
  const { openMobileNav } = useUIStore()
  const eventsById = useCalendarStore((s) => s.events)
  const loaded = useCalendarStore((s) => s.loaded)
  const markSeen = useCalendarStore((s) => s.markSeen)
  const [params, setParams] = useSearchParams()
  const linked = params.get('event')
  const now = useNow()
  const locale = dateLocale()
  const [selected, setSelected] = useState<string | null>(null)
  const [tab, setTab] = useState<Tab>('upcoming')
  /** The new-event form, on a day (or none picked). */
  const [creating, setCreating] = useState<{ day: string | null } | null>(null)

  const events = useMemo(() => Object.values(eventsById), [eventsById])
  const days = useMemo(() => byDay(events), [events])
  const next = nextEvent(events, now)
  const upcoming = events.filter((e) => phase(e, now) !== 'past')
  const past = events.filter((e) => phase(e, now) === 'past')

  // What came in is seen once the calendar is open (and again on the way out).
  useEffect(() => {
    markSeen()
    return () => markSeen()
  }, [markSeen, eventsById])

  // A link to an event (a notice's key, a push): its day, highlighted.
  useEffect(() => {
    const e = linked ? eventsById[linked] : undefined
    if (!e) return
    setSelected(dayKey(new Date(e.startsAt)))
    if (phase(e, now) === 'past') setTab('past')
    const timer = window.setTimeout(() => setParams({}, { replace: true }), 2500)
    return () => window.clearTimeout(timer)
  }, [linked, eventsById, now, setParams])

  const groups = (items: CalendarEvent[], newestFirst = false) => {
    const entries = [...byDay(items).entries()]
    if (newestFirst) entries.reverse()
    return entries.map(([key, list]) => <DayGroup key={key} day={key} events={newestFirst ? [...list].reverse() : list} now={now} linked={linked} />)
  }

  const tabs: { id: Tab; label: string; count: number }[] = [
    { id: 'upcoming', label: t('calendar.tabUpcoming'), count: upcoming.length },
    { id: 'past', label: t('calendar.tabPast'), count: past.length },
  ]

  function agenda() {
    if (!loaded) {
      return (
        <div className="space-y-3" aria-busy>
          <div className="h-44 rounded-2xl bg-bg-secondary animate-pulse" />
          <div className="h-32 rounded-2xl bg-bg-secondary animate-pulse" />
        </div>
      )
    }
    if (selected) {
      const list = days.get(selected) ?? []
      return (
        <div className="space-y-3">
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex min-w-0 items-center gap-1 rounded-full bg-brand/15 pl-3 pr-1 py-1 text-xs font-bold text-text-brand">
              <span className="truncate first-letter:uppercase">{dayTitle(selected, now, locale, t)}</span>
              <button
                type="button"
                onClick={() => setSelected(null)}
                aria-label={t('calendar.allUpcoming')}
                title={t('calendar.allUpcoming')}
                className="w-5 h-5 shrink-0 rounded-full flex items-center justify-center hover:bg-brand/20 cursor-pointer"
              >
                <X size={12} />
              </button>
            </span>
            <button type="button" onClick={() => setSelected(null)} className="shrink-0 text-xs font-semibold text-text-brand hover:underline cursor-pointer">
              {t('calendar.allUpcoming')}
            </button>
          </div>
          {list.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line p-8 text-center text-sm text-text-muted">{t('calendar.emptyDay')}</p>
          ) : (
            <div className="rounded-2xl border border-line bg-bg-secondary divide-y divide-line overflow-hidden">
              {list.map((e) => (
                <EventRow key={e.id} event={e} now={now} highlight={e.id === linked} />
              ))}
            </div>
          )}
          {selected >= dayKey(new Date(now)) && <NewOnDay onClick={() => setCreating({ day: selected })} />}
        </div>
      )
    }
    if (events.length === 0) {
      return (
        <div className="rounded-2xl border border-dashed border-line p-8 text-center" data-testid="calendar-empty">
          <div className="mx-auto mb-3 w-12 h-12 rounded-2xl bg-brand/15 text-brand flex items-center justify-center">
            <CalendarDays size={24} />
          </div>
          <h2 className="text-base font-extrabold text-text-primary">{t('calendar.emptyTitle')}</h2>
          <p className="mx-auto mt-1 max-w-sm text-sm text-text-muted leading-relaxed">{t('calendar.emptyBody')}</p>
          <button
            type="button"
            onClick={() => setCreating({ day: null })}
            className="mt-4 h-9 px-4 rounded-lg bg-brand hover:bg-brand-hover text-white text-sm font-bold inline-flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <CalendarPlus size={15} />
            {t('calendar.new')}
          </button>
        </div>
      )
    }
    return (
      <div className="space-y-5">
        <div role="tablist" aria-label={t('calendar.title')} className="inline-flex rounded-xl bg-bg-secondary border border-line p-1 gap-1">
          {tabs.map((x) => (
            <button
              key={x.id}
              type="button"
              role="tab"
              aria-selected={tab === x.id}
              onClick={() => setTab(x.id)}
              className={`h-8 px-3 rounded-lg text-xs font-bold flex items-center gap-1.5 transition-colors cursor-pointer ${
                tab === x.id ? 'bg-bg-surface text-text-primary shadow-sm' : 'text-text-muted hover:text-text-primary'
              }`}
            >
              {x.label}
              <span className={`min-w-5 h-5 px-1.5 rounded-full text-[10px] tabular-nums flex items-center justify-center ${tab === x.id ? 'bg-brand text-white' : 'bg-bg-surface text-text-secondary'}`}>
                {x.count}
              </span>
            </button>
          ))}
        </div>
        {tab === 'upcoming' ? (
          <>
            {next && <NextCard event={next} now={now} highlight={next.id === linked} />}
            {groups(upcoming.filter((e) => e.id !== next?.id))}
            {upcoming.length === 0 && <p className="px-1 text-sm text-text-muted">{t('calendar.nothingAhead')}</p>}
          </>
        ) : past.length ? (
          groups(past, true)
        ) : (
          <p className="px-1 text-sm text-text-muted">{t('calendar.nothingPast')}</p>
        )}
      </div>
    )
  }

  return (
    <div className="flex flex-col h-full min-h-0" data-testid="calendar-page">
      <div className="min-h-12 py-1 px-3 sm:px-4 flex items-center gap-2 border-b border-line shrink-0 bg-bg-column">
        <button onClick={openMobileNav} className="p-1 -ml-1 text-text-muted hover:text-text-primary md:hidden cursor-pointer shrink-0" title={t('friends.openMenu')}>
          <Menu size={20} />
        </button>
        <CalendarDays size={20} className="text-text-muted shrink-0" />
        <h1 className="font-bold text-sm text-text-primary">{t('calendar.title')}</h1>
        {upcoming.length > 0 && <span className="text-xs text-text-muted">· {t('calendar.upcomingCount', { count: upcoming.length })}</span>}
        <button
          type="button"
          onClick={() => setCreating({ day: selected })}
          data-testid="calendar-new"
          className="ml-auto h-8 px-3 rounded-lg bg-brand hover:bg-brand-hover text-white text-xs font-bold flex items-center gap-1.5 transition-colors cursor-pointer shrink-0"
        >
          <CalendarPlus size={14} />
          <span className="hidden sm:inline">{t('calendar.new')}</span>
        </button>
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto">
        <div className="mx-auto w-full max-w-5xl p-3 sm:p-6 grid gap-5 lg:gap-8 lg:grid-cols-[20rem_minmax(0,1fr)] items-start">
          <aside className="space-y-3 lg:sticky lg:top-0">
            <Month events={days} selected={selected} onSelect={setSelected} onCreate={(day) => setCreating({ day })} now={now} />
          </aside>
          {/* How it works comes after the agenda, in its column (at the end on a phone). */}
          <div className="min-w-0 space-y-6">
            {agenda()}
            {loaded && <HowItWorks />}
          </div>
        </div>
      </div>

      <CreateEventModal
        open={creating !== null}
        day={creating?.day ?? null}
        onClose={() => setCreating(null)}
        onCreated={(event) => {
          setCreating(null)
          setSelected(dayKey(new Date(event.startsAt)))
          setParams({ event: event.id }, { replace: true })
          toast.success(t('calendar.created', { title: event.title }))
        }}
      />
    </div>
  )
}
