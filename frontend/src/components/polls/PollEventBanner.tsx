import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router-dom'
import { CalendarCheck, CalendarClock, ChevronRight } from 'lucide-react'
import { dateLocale } from '@/i18n'
import { formatWhen } from '@/lib/calendar'
import type { Poll } from '@/stores/pollStore'

/** The mark of an option that is a moment (it can go into calendars); green on the one that won. */
export function MomentMark({ startsAt, won = false }: { startsAt: string; won?: boolean }) {
  const { t } = useTranslation()
  const Icon = won ? CalendarCheck : CalendarClock
  return (
    <Icon
      size={13}
      className={`shrink-0 ${won ? 'text-text-success' : 'text-text-muted'}`}
      aria-label={won ? t('poll.momentWon') : t('poll.moment')}
    >
      <title>{formatWhen(startsAt, dateLocale())}</title>
    </Icon>
  )
}

/**
 * A date poll that ended: what it scheduled ("Marcado: sáb., 21 de nov. · 18:00"), with a key
 * to the calendar. Shown in the poll's card and its details.
 */
export function PollEventBanner({ event, className = '' }: { event: NonNullable<Poll['event']>; className?: string }) {
  const { t } = useTranslation()
  const navigate = useNavigate()
  return (
    <div
      className={`flex items-center gap-2.5 rounded-xl border border-success/30 bg-success/10 px-3 py-2 ${className}`}
      data-testid="poll-event-banner"
      onClick={(e) => e.stopPropagation()}
    >
      <CalendarCheck size={16} className="shrink-0 text-text-success" />
      <div className="min-w-0 flex-1">
        <p className="text-xs font-bold text-text-primary">{t('poll.scheduled', { when: formatWhen(event.startsAt, dateLocale()) })}</p>
        <p className="text-[11px] text-text-muted">{t('poll.scheduledHint')}</p>
      </div>
      <button
        type="button"
        onClick={() => navigate(`/app/calendar?event=${event.id}`)}
        className="shrink-0 flex items-center gap-0.5 rounded-lg px-2 py-1 text-xs font-bold text-text-success hover:bg-success/15 transition-colors cursor-pointer"
      >
        {t('poll.seeInCalendar')}
        <ChevronRight size={14} />
      </button>
    </div>
  )
}
