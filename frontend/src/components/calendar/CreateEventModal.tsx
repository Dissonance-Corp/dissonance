import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as Dialog from '@radix-ui/react-dialog'
import { AlertCircle, CalendarPlus, Check, Search, Users, X } from 'lucide-react'
import { dateLocale } from '@/i18n'
import { dayKey, defaultStart, formatWhen } from '@/lib/calendar'
import { useCalendarStore, type CreateProblem, type InvitablePerson, type InvitableServer } from '@/stores/calendarStore'
import type { CalendarEvent } from '@/lib/calendar'

const MAX_INVITEES = 50

const pad = (n: number) => String(n).padStart(2, '0')

function Face({ person, size = 'w-8 h-8' }: { person: InvitablePerson; size?: string }) {
  const name = person.displayName ?? person.username ?? '?'
  return (
    <Avatar.Root className={`${size} shrink-0 rounded-full overflow-hidden flex items-center justify-center bg-brand`}>
      <PersonImage src={person.avatarUrl ?? undefined} alt="" className="w-full h-full object-cover" />
      <Avatar.Fallback className="text-[11px] font-bold text-white">{name[0]?.toUpperCase()}</Avatar.Fallback>
    </Avatar.Root>
  )
}

function ServerFace({ server }: { server: InvitableServer }) {
  return (
    <Avatar.Root className="w-8 h-8 shrink-0 rounded-xl overflow-hidden flex items-center justify-center bg-bg-surface">
      <PersonImage src={server.iconUrl ?? undefined} alt="" className="w-full h-full object-cover" />
      <Avatar.Fallback className="text-[11px] font-bold text-text-primary">{server.name[0]?.toUpperCase()}</Avatar.Fallback>
    </Avatar.Root>
  )
}

/**
 * A new event of mine, on the day picked in the month (web and app alike): a name, the day and
 * the time, what it is about, and the people invited, found by name among my friends and the
 * people of my servers. Each one gets an invite to accept or refuse. A server I manage can be
 * invited whole: everyone in it (and whoever joins later) gets the invite.
 */
export function CreateEventModal({
  open,
  day,
  onClose,
  onCreated,
}: {
  open: boolean
  /** The day picked in the month ("2026-11-21"), if any: the event starts on it. */
  day: string | null
  onClose: () => void
  onCreated: (event: CalendarEvent) => void
}) {
  const { t } = useTranslation()
  const [title, setTitle] = useState('')
  const [date, setDate] = useState('')
  const [time, setTime] = useState('')
  const [description, setDescription] = useState('')
  const [query, setQuery] = useState('')
  const [found, setFound] = useState<InvitablePerson[]>([])
  const [searched, setSearched] = useState(false)
  const [picked, setPicked] = useState<InvitablePerson[]>([])
  const [servers, setServers] = useState<InvitableServer[]>([])
  const [server, setServer] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  // Opening starts over, on the day picked (20:00, or soon when that went by).
  useEffect(() => {
    if (!open) return
    const start = defaultStart(day)
    setTitle('')
    setDate(dayKey(start))
    setTime(`${pad(start.getHours())}:${pad(start.getMinutes())}`)
    setDescription('')
    setQuery('')
    setPicked([])
    setServer(null)
    setError(null)
    setBusy(false)
  }, [open, day])

  // The servers I can invite whole (none: the section isn't shown).
  useEffect(() => {
    if (!open) return
    let live = true
    void useCalendarStore.getState().invitableServers().then((list) => {
      if (live) setServers(list)
    })
    return () => {
      live = false
    }
  }, [open])

  // Who matches the search (everyone I can invite, while it is empty), a moment after typing.
  useEffect(() => {
    if (!open) return
    let live = true
    const timer = window.setTimeout(async () => {
      const people = await useCalendarStore.getState().searchPeople(query.trim())
      if (!live) return
      setFound(people)
      setSearched(true)
    }, 200)
    return () => {
      live = false
      window.clearTimeout(timer)
    }
  }, [open, query])

  const start = date && time ? new Date(`${date}T${time}`) : null
  const full = picked.length >= MAX_INVITEES

  function toggle(person: InvitablePerson) {
    setPicked((now) =>
      now.some((p) => p.id === person.id) ? now.filter((p) => p.id !== person.id) : full ? now : [...now, person]
    )
  }

  const problems: Record<CreateProblem, string> = {
    title: t('calendar.form.needTitle'),
    description: t('calendar.form.tooLong'),
    starts_at: t('calendar.form.needFuture'),
    invitees: t('calendar.form.tooMany', { max: MAX_INVITEES }),
    not_invitable: t('calendar.form.notInvitable'),
    failed: t('calendar.error.create'),
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!title.trim()) return setError(problems.title)
    if (!start || Number.isNaN(start.getTime()) || start.getTime() <= Date.now()) return setError(problems.starts_at)
    setBusy(true)
    setError(null)
    const result = await useCalendarStore.getState().create({
      title: title.trim(),
      startsAt: start.toISOString(),
      description: description.trim() || undefined,
      invitees: picked.map((p) => p.id),
      ...(server ? { server } : {}),
    })
    setBusy(false)
    if ('event' in result) onCreated(result.event)
    else setError(problems[result.problem])
  }

  const field =
    'w-full px-4 py-2.5 rounded-xl bg-bg-secondary text-sm text-text-primary placeholder-text-muted outline-none border border-border/70 focus:border-brand transition-colors'
  const label = 'block text-xs font-bold uppercase tracking-wider text-text-secondary'

  return (
    <Dialog.Root open={open} onOpenChange={(v) => !v && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/75 backdrop-blur-xs z-50 animate-in fade-in duration-150" />
        <Dialog.Content
          data-testid="calendar-create"
          className="fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[calc(100%-2rem)] max-w-lg max-h-[90vh] overflow-y-auto bg-bg-primary text-text-primary rounded-2xl border border-border p-6 shadow-2xl z-50 focus:outline-none animate-in fade-in zoom-in-95 duration-150"
        >
          <div className="flex items-center justify-between pb-3 border-b border-border/40">
            <div className="flex items-center gap-2.5">
              <div className="w-8 h-8 rounded-lg bg-brand/20 text-brand flex items-center justify-center">
                <CalendarPlus size={18} />
              </div>
              <Dialog.Title className="text-lg font-bold text-text-primary tracking-tight">{t('calendar.form.heading')}</Dialog.Title>
            </div>
            <button
              type="button"
              onClick={onClose}
              className="p-1.5 rounded-lg text-text-muted hover:text-text-primary hover:bg-bg-surface transition-colors cursor-pointer"
              title={t('common.close')}
              aria-label={t('common.close')}
            >
              <X size={18} />
            </button>
          </div>
          <Dialog.Description className="sr-only">{t('calendar.form.inviteHint')}</Dialog.Description>

          <form onSubmit={submit} className="mt-4 space-y-5">
            {error && (
              <div role="alert" className="p-3 rounded-xl bg-danger/10 border border-danger/30 text-danger text-xs flex items-center gap-2 font-medium">
                <AlertCircle size={15} className="shrink-0" />
                <span>{error}</span>
              </div>
            )}

            <div className="space-y-1.5">
              <label htmlFor="calendar-title" className={label}>
                {t('calendar.form.title')}
              </label>
              <input
                id="calendar-title"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                maxLength={100}
                placeholder={t('calendar.form.titlePlaceholder')}
                autoFocus
                className={field}
              />
            </div>

            <div className="grid grid-cols-[minmax(0,1fr)_8rem] gap-3">
              <div className="space-y-1.5">
                <label htmlFor="calendar-date" className={label}>
                  {t('calendar.form.date')}
                </label>
                <input id="calendar-date" type="date" value={date} onChange={(e) => setDate(e.target.value)} required className={field} />
              </div>
              <div className="space-y-1.5">
                <label htmlFor="calendar-time" className={label}>
                  {t('calendar.form.time')}
                </label>
                <input id="calendar-time" type="time" value={time} onChange={(e) => setTime(e.target.value)} required className={field} />
              </div>
            </div>
            {start && !Number.isNaN(start.getTime()) && (
              <p className="-mt-3 px-1 text-[11px] text-text-muted first-letter:uppercase">{formatWhen(start.toISOString(), dateLocale())}</p>
            )}

            <div className="space-y-1.5">
              <label htmlFor="calendar-description" className={label}>
                {t('calendar.form.description')}
              </label>
              <textarea
                id="calendar-description"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                maxLength={1000}
                rows={3}
                placeholder={t('calendar.form.descriptionPlaceholder')}
                className={`${field} resize-none`}
              />
            </div>

            {servers.length > 0 && (
              <div className="space-y-2">
                <span className={label}>{t('calendar.form.inviteServer')}</span>
                <p className="text-[11px] text-text-muted leading-relaxed">{t('calendar.form.inviteServerHint')}</p>
                <div className="max-h-40 overflow-y-auto space-y-1 p-0.5" role="radiogroup" aria-label={t('calendar.form.inviteServer')} data-testid="calendar-servers">
                  {servers.map((s) => {
                    const on = server === s.id
                    return (
                      <button
                        key={s.id}
                        type="button"
                        role="radio"
                        aria-checked={on}
                        onClick={() => setServer(on ? null : s.id)}
                        className={`flex items-center gap-3 w-full px-3 py-2 rounded-xl text-left bg-bg-secondary cursor-pointer transition-colors ${
                          on ? 'ring-1 ring-brand' : 'hover:bg-bg-surface'
                        }`}
                      >
                        <ServerFace server={s} />
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-sm font-semibold text-text-primary">{s.name}</span>
                          <span className="flex items-center gap-1 text-xs text-text-muted">
                            <Users size={12} />
                            {t('calendar.form.serverMembers', { n: s.members })}
                          </span>
                        </span>
                        <span
                          aria-hidden
                          className={`w-5 h-5 shrink-0 rounded-full flex items-center justify-center border ${on ? 'bg-brand border-brand text-white' : 'border-border text-transparent'}`}
                        >
                          <Check size={14} />
                        </span>
                      </button>
                    )
                  })}
                </div>
              </div>
            )}

            <div className="space-y-2">
              <div className="flex items-baseline justify-between gap-2">
                <span className={label}>{t('calendar.form.invite')}</span>
                {picked.length > 0 && <span className="text-[11px] font-semibold text-text-muted">{t('calendar.form.invitedCount', { n: picked.length })}</span>}
              </div>
              <p className="text-[11px] text-text-muted leading-relaxed">{t('calendar.form.inviteHint')}</p>

              {picked.length > 0 && (
                <div className="flex flex-wrap gap-1.5" data-testid="calendar-invited">
                  {picked.map((p) => (
                    <span key={p.id} className="inline-flex items-center gap-1.5 rounded-full bg-brand/15 py-0.5 pl-0.5 pr-1 text-xs font-semibold text-text-brand">
                      <Face person={p} size="w-5 h-5" />
                      <span className="max-w-[10rem] truncate">{p.displayName ?? p.username}</span>
                      <button
                        type="button"
                        onClick={() => toggle(p)}
                        aria-label={t('calendar.form.uninvite', { name: p.displayName ?? p.username ?? '' })}
                        className="w-4 h-4 rounded-full flex items-center justify-center hover:bg-brand/20 cursor-pointer"
                      >
                        <X size={11} />
                      </button>
                    </span>
                  ))}
                </div>
              )}

              <div className="relative">
                <Search size={15} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted pointer-events-none" />
                <input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={t('calendar.form.search')}
                  aria-label={t('calendar.form.search')}
                  className={`${field} pl-10`}
                />
              </div>
              <div className="max-h-48 overflow-y-auto space-y-1 p-0.5" role="listbox" aria-multiselectable aria-label={t('calendar.form.invite')}>
                {searched && found.length === 0 ? (
                  <p className="text-xs py-4 text-center text-text-muted">{t(query.trim() ? 'calendar.form.noneFound' : 'calendar.form.nobody')}</p>
                ) : (
                  found.map((person) => {
                    const on = picked.some((p) => p.id === person.id)
                    return (
                      <button
                        key={person.id}
                        type="button"
                        role="option"
                        aria-selected={on}
                        disabled={!on && full}
                        onClick={() => toggle(person)}
                        className={`flex items-center gap-3 w-full px-3 py-2 rounded-xl text-left bg-bg-secondary cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed transition-colors ${
                          on ? 'ring-1 ring-brand' : 'hover:bg-bg-surface'
                        }`}
                      >
                        <Face person={person} />
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-sm font-semibold text-text-primary">{person.displayName ?? person.username}</span>
                          {person.username && <span className="block truncate text-xs text-text-muted">@{person.username}</span>}
                        </span>
                        {person.friend && (
                          <span className="shrink-0 rounded-full bg-bg-surface px-2 py-0.5 text-[10px] font-bold text-text-secondary">{t('calendar.form.friend')}</span>
                        )}
                        <span
                          aria-hidden
                          className={`w-5 h-5 shrink-0 rounded flex items-center justify-center border ${on ? 'bg-brand border-brand text-white' : 'border-border text-transparent'}`}
                        >
                          <Check size={14} />
                        </span>
                      </button>
                    )
                  })
                )}
              </div>
              {full && <p className="text-xs text-text-warning">{problems.invitees}</p>}
            </div>

            <button
              type="submit"
              disabled={busy}
              className="w-full py-3 px-4 rounded-full bg-brand hover:bg-brand-hover text-white font-bold text-sm tracking-tight transition-all shadow-md hover:shadow-lg cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed"
            >
              {t(busy ? 'calendar.form.creating' : 'calendar.form.create')}
            </button>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
