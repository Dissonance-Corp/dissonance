/**
 * CreatePollModal — Modal for creating interactive polls in Dissonance.
 *
 * Implements title, multiple voting options, community suggestion settings,
 * multiple choice, comments toggle, and expiration date.
 */

import i18n, { dateLocale } from '@/i18n'
import { useTranslation } from 'react-i18next'
import { useState, useRef, useEffect } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import {
  Vote,
  X,
  Plus,
  Check,
  Calendar,
  Clock,
  ChevronDown,
  AlertCircle,
  CalendarCheck,
} from 'lucide-react'
import { dayAt, formatWhen, nextWeekday, toLocalInput } from '@/lib/calendar'
import { usePollStore } from '@/stores/pollStore'
import { useAuth } from '@/hooks/useAuth'

interface Props {
  open: boolean
  onClose: () => void
  channelId: string
  /** Where the poll lives: a server channel or a DM conversation. */
  scope: 'channel' | 'dm'
  onPollCreated?: (pollId: string, title: string) => void
}

function formatDatetimeToText(isoString: string): string {
  if (!isoString) return ''
  const date = new Date(isoString)
  if (isNaN(date.getTime())) return isoString

  const locale = dateLocale()
  const weekday = date.toLocaleDateString(locale, { weekday: 'long' })
  const capitalizedWeekday = weekday.charAt(0).toUpperCase() + weekday.slice(1)
  const day = date.toLocaleDateString(locale, { day: '2-digit', month: '2-digit' })
  const time = date.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
  return i18n.t('poll.at', { date: `${capitalizedWeekday}, ${day}`, time })
}

function formatExpirationDisplay(isoString: string): string {
  if (!isoString) return i18n.t('poll.pickDate')
  const date = new Date(isoString)
  if (isNaN(date.getTime())) return isoString

  const locale = dateLocale()
  const day = date.toLocaleDateString(locale, { day: '2-digit', month: '2-digit', year: 'numeric' })
  const time = date.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
  return i18n.t('poll.at', { date: day, time })
}

function getDefaultExpirationDate(): string {
  const d = new Date()
  d.setDate(d.getDate() + 7)
  return toLocalInput(d)
}

/** An option: its text, and the moment it stands for (a `datetime-local` value) when it is one. */
interface DraftOption {
  text: string
  startsAt: string | null
}

/** An option for a moment: the text reads it ("Sábado, 21/11 às 18:00"). */
function momentOption(date: Date): DraftOption {
  const local = toLocalInput(date)
  return { text: formatDatetimeToText(local), startsAt: local }
}

/** The usual weekend: the coming Saturday at 18:00 and 20:00, and the Sunday after it at 16:00. */
function weekendOptions(): DraftOption[] {
  const saturday = nextWeekday(6, 18, 0)
  const sunday = new Date(saturday)
  sunday.setDate(sunday.getDate() + 1)
  sunday.setHours(16, 0, 0, 0)
  return [momentOption(saturday), momentOption(nextWeekday(6, 20, 0)), momentOption(sunday)]
}

/** The first moment among the options, if any. */
function firstMoment(options: DraftOption[]): Date | null {
  const times = options.filter((o) => o.startsAt && o.text.trim()).map((o) => new Date(o.startsAt as string).getTime())
  return times.length ? new Date(Math.min(...times)) : null
}

/** A date poll closes before its first moment (an hour before), or the winner would be over already. */
function closeBefore(first: Date): string {
  const d = new Date(first.getTime() - 60 * 60 * 1000)
  const soonest = new Date(Date.now() + 10 * 60 * 1000)
  return toLocalInput(d.getTime() > soonest.getTime() ? d : soonest)
}

export function CreatePollModal({ open, onClose, channelId, scope, onPollCreated }: Props) {
  const { t } = useTranslation()
  const { currentUser } = useAuth()
  const createPoll = usePollStore((s) => s.createPoll)
  const expirationInputRef = useRef<HTMLInputElement>(null)

  const at = (date: string, time: string) => t('poll.at', { date, time })
  const [title, setTitle] = useState(() => t('poll.sampleTitle'))
  // `/poll question` opens the form with that question.
  const preset = usePollStore((s) => s.createPollTitle)
  useEffect(() => {
    if (open && preset) setTitle(preset)
  }, [open, preset])
  // The usual weekend: real moments, so the winner can go into calendars.
  const [options, setOptions] = useState<DraftOption[]>(() => weekendOptions())
  const [allowSuggestions, setAllowSuggestions] = useState(true)
  const [multipleChoice, setMultipleChoice] = useState(false)
  const [allowComments, setAllowComments] = useState(true)
  const [expiresAt, setExpiresAtRaw] = useState(() => {
    const first = firstMoment(weekendOptions())
    const week = getDefaultExpirationDate()
    return first && new Date(week) >= first ? closeBefore(first) : week
  })
  // Picked by hand: no longer moved to follow the options' dates.
  const [expiryTouched, setExpiryTouched] = useState(false)
  const setExpiresAt = (value: string) => {
    setExpiryTouched(true)
    setExpiresAtRaw(value)
  }
  const first = firstMoment(options)
  const closesAfterFirst = Boolean(first && expiresAt && new Date(expiresAt) >= first)

  // A date earlier than the close: the close follows (until it's picked by hand).
  useEffect(() => {
    if (!expiryTouched && first && expiresAt && new Date(expiresAt) >= first) setExpiresAtRaw(closeBefore(first))
  }, [first?.getTime(), expiryTouched]) // eslint-disable-line react-hooks/exhaustive-deps
  const [error, setError] = useState<string | null>(null)
  const [submitting, setSubmitting] = useState(false)

  function openExpirationPicker() {
    if (expirationInputRef.current) {
      if (typeof expirationInputRef.current.showPicker === 'function') {
        expirationInputRef.current.showPicker()
      } else {
        expirationInputRef.current.focus()
      }
    }
  }

  function handleAddOption() {
    if (options.length >= 10) return
    setOptions((prev) => [...prev, { text: '', startsAt: null }])
  }

  /** Rewording an option keeps its moment; picking a date (or a preset) sets both. */
  function handleOptionChange(index: number, val: string | DraftOption) {
    setOptions((prev) => {
      const next = [...prev]
      next[index] = typeof val === 'string' ? { ...next[index], text: val } : val
      return next
    })
  }

  function handleRemoveOption(index: number) {
    if (options.length <= 2) {
      setError(t('poll.minOptions'))
      return
    }
    setError(null)
    setOptions((prev) => prev.filter((_, i) => i !== index))
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    setError(null)
    if (submitting) return

    const trimmedTitle = title.trim()
    if (!trimmedTitle) {
      setError(t('poll.needTitle'))
      return
    }

    const validOptions = options
      .map((o) => ({ text: o.text.trim(), startsAt: o.startsAt }))
      .filter((o) => o.text)
    if (validOptions.length < 2) {
      setError(t('poll.needOptions'))
      return
    }

    if (!currentUser) return

    setSubmitting(true)
    const poll = await createPoll({
      scope,
      channelId,
      title: trimmedTitle,
      options: validOptions,
      allowSuggestions,
      multipleChoice,
      allowComments,
      expiresAt: expiresAt.trim() || null,
    })
    setSubmitting(false)

    // On failure the store already showed an error toast; keep the form open.
    if (!poll) return

    onPollCreated?.(poll.id, poll.title)
    onClose()
  }

  return (
    <Dialog.Root open={open} onOpenChange={(isOpen) => !isOpen && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-black/75 backdrop-blur-xs z-50 animate-in fade-in duration-150" />
        <Dialog.Content className="fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-full max-w-lg max-h-[90vh] overflow-y-auto bg-bg-primary text-text-primary rounded-2xl border border-border p-6 shadow-2xl z-50 focus:outline-none animate-in fade-in zoom-in-95 duration-150 select-none">
          {/* Header */}
          <div className="flex items-center justify-between pb-3 border-b border-border/40">
            <div className="flex items-center gap-2.5">
              <div className="w-8 h-8 rounded-lg bg-brand/20 text-brand flex items-center justify-center">
                <Vote size={18} />
              </div>
              <Dialog.Title className="text-lg font-bold text-text-primary tracking-tight">
                {t('poll.new')}
              </Dialog.Title>
            </div>
            <button
              onClick={onClose}
              className="p-1.5 rounded-lg text-text-muted hover:text-text-primary hover:bg-bg-surface transition-colors cursor-pointer"
              title={t('common.close')}
            >
              <X size={18} />
            </button>
          </div>

          <form onSubmit={handleSubmit} className="mt-4 space-y-5">
            {error && (
              <div className="p-3 rounded-xl bg-danger/10 border border-danger/30 text-danger text-xs flex items-center gap-2 font-medium">
                <AlertCircle size={15} className="shrink-0" />
                <span>{error}</span>
              </div>
            )}

            {/* Title Field */}
            <div className="space-y-1.5">
              <label className="block text-xs font-bold uppercase tracking-wider text-text-secondary">
                {t('poll.titleLabel')}
              </label>
              <input
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                placeholder={t('poll.titlePlaceholder', { example: t('poll.sampleTitle') })}
                autoFocus
                className="w-full px-4 py-2.5 rounded-xl bg-bg-secondary text-sm text-text-primary placeholder-text-muted outline-none border border-border/70 focus:border-brand transition-colors"
              />
            </div>

            {/* Options List */}
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <label className="block text-xs font-bold uppercase tracking-wider text-text-secondary">
                  {t('poll.optionsLabel')}
                </label>
                <span className="text-[11px] text-text-muted">{t('poll.optionsHint')}</span>
              </div>

              <div className="space-y-2">
                {options.map((opt, idx) => (
                  <div key={idx} className="relative flex items-center gap-2">
                    {/* The option's moment: filled when it has one (then it can go into calendars). */}
                    <label
                      className={`w-9 h-9 rounded-xl border flex items-center justify-center transition-all cursor-pointer shrink-0 relative shadow-xs ${
                        opt.startsAt
                          ? 'bg-brand text-white border-brand'
                          : 'bg-brand/20 hover:bg-brand text-brand hover:text-white border-brand/40'
                      }`}
                      title={opt.startsAt ? formatWhen(new Date(opt.startsAt).toISOString(), dateLocale()) : t('poll.pickOptionDate')}
                    >
                      <Clock size={16} />
                      <input
                        type="datetime-local"
                        value={opt.startsAt ?? ''}
                        aria-label={t('poll.pickOptionDate')}
                        className="absolute inset-0 opacity-0 cursor-pointer w-full h-full"
                        onChange={(e) => {
                          if (e.target.value) {
                            handleOptionChange(idx, { text: formatDatetimeToText(e.target.value), startsAt: e.target.value })
                          }
                        }}
                      />
                    </label>

                    <input
                      value={opt.text}
                      onChange={(e) => handleOptionChange(idx, e.target.value)}
                      placeholder={t('poll.optionPlaceholder', { n: idx + 1, example: at(t('poll.saturday'), '18:00') })}
                      className="flex-1 px-4 py-2.5 rounded-xl bg-bg-secondary text-sm text-text-primary placeholder-text-muted outline-none border border-border/70 focus:border-brand transition-colors"
                    />

                    {options.length > 2 && (
                      <button
                        type="button"
                        onClick={() => handleRemoveOption(idx)}
                        className="p-2 rounded-lg text-text-muted hover:text-danger hover:bg-bg-active transition-colors cursor-pointer shrink-0"
                        title={t('poll.removeOption')}
                      >
                        <X size={15} />
                      </button>
                    )}
                  </div>
                ))}
              </div>

              {/* Quick suggestion pills: real moments (the coming Saturday, tomorrow...). */}
              <div className="flex flex-wrap gap-1.5 pt-1">
                {[
                  { label: at(t('poll.today'), '19:00'), date: dayAt(0, 19, 0) },
                  { label: at(t('poll.tomorrow'), '20:00'), date: dayAt(1, 20, 0) },
                  { label: at(t('poll.saturday'), '18:00'), date: nextWeekday(6, 18, 0) },
                  { label: at(t('poll.saturday'), '20:00'), date: nextWeekday(6, 20, 0) },
                  { label: at(t('poll.sunday'), '16:00'), date: nextWeekday(0, 16, 0) },
                ]
                  .filter((preset) => preset.date.getTime() > Date.now())
                  .map((preset) => (
                    <button
                      key={preset.label}
                      type="button"
                      onClick={() => {
                        const option = momentOption(preset.date)
                        const emptyIdx = options.findIndex((o) => !o.text.trim())
                        if (emptyIdx !== -1) {
                          handleOptionChange(emptyIdx, option)
                        } else if (options.length < 10) {
                          setOptions((prev) => [...prev, option])
                        }
                      }}
                      className="text-[11px] px-2.5 py-1 rounded-full bg-bg-secondary hover:bg-bg-surface text-text-secondary hover:text-white border border-border transition-colors cursor-pointer"
                    >
                      + {preset.label}
                    </button>
                  ))}
              </div>

              {/* What the dates are for. */}
              {first && (
                <p className="flex items-start gap-2 rounded-xl bg-brand/10 px-3 py-2 text-[11px] leading-relaxed text-text-secondary" data-testid="poll-calendar-hint">
                  <CalendarCheck size={14} className="mt-px shrink-0 text-brand" />
                  {t('poll.calendarHint')}
                </p>
              )}

              {options.length < 10 && (
                <button
                  type="button"
                  onClick={handleAddOption}
                  className="w-full py-2.5 px-4 rounded-xl border border-dashed border-border hover:border-brand bg-bg-secondary/60 hover:bg-bg-secondary text-xs font-semibold text-text-secondary hover:text-text-primary flex items-center justify-center gap-1.5 transition-all cursor-pointer mt-1"
                >
                  <Plus size={15} />
                  <span>{t('poll.addOption')}</span>
                </button>
              )}
            </div>

            {/* Settings */}
            <div className="space-y-3 pt-2 border-t border-border/40">
              <span className="block text-xs font-bold uppercase tracking-wider text-text-secondary">
                {t('poll.settings')}
              </span>

              <div className="space-y-2.5">
                {/* Allow Suggestions */}
                <button
                  type="button"
                  onClick={() => setAllowSuggestions(!allowSuggestions)}
                  className="flex items-center gap-3 w-full text-left cursor-pointer group"
                >
                  <div
                    className={`w-5 h-5 rounded-full flex items-center justify-center transition-colors shrink-0 ${
                      allowSuggestions
                        ? 'bg-brand text-white'
                        : 'border border-border bg-bg-secondary'
                    }`}
                  >
                    {allowSuggestions && <Check size={12} strokeWidth={3} />}
                  </div>
                  <span className="text-xs font-medium text-text-primary group-hover:text-white">
                    {t('poll.allowSuggestions')}
                  </span>
                </button>

                {/* Multiple choice */}
                <button
                  type="button"
                  onClick={() => setMultipleChoice(!multipleChoice)}
                  className="flex items-center gap-3 w-full text-left cursor-pointer group"
                >
                  <div
                    className={`w-5 h-5 rounded-full flex items-center justify-center transition-colors shrink-0 ${
                      multipleChoice
                        ? 'bg-brand text-white'
                        : 'border border-border bg-bg-secondary'
                    }`}
                  >
                    {multipleChoice && <Check size={12} strokeWidth={3} />}
                  </div>
                  <span className="text-xs font-medium text-text-primary group-hover:text-white">
                    {t('poll.multiple')}
                  </span>
                </button>

                {/* Allow comments */}
                <button
                  type="button"
                  onClick={() => setAllowComments(!allowComments)}
                  className="flex items-center gap-3 w-full text-left cursor-pointer group"
                >
                  <div
                    className={`w-5 h-5 rounded-full flex items-center justify-center transition-colors shrink-0 ${
                      allowComments
                        ? 'bg-brand text-white'
                        : 'border border-border bg-bg-secondary'
                    }`}
                  >
                    {allowComments && <Check size={12} strokeWidth={3} />}
                  </div>
                  <span className="text-xs font-medium text-text-primary group-hover:text-white">
                    {t('poll.allowComments')}
                  </span>
                </button>
              </div>

              {/* Expiration Date Input with Highlighted Left Button */}
              <div className="pt-2">
                <label className="block text-xs font-semibold text-text-muted mb-1.5">
                  {t('poll.closeIn')}
                </label>
                <div
                  onClick={openExpirationPicker}
                  className="relative flex items-center gap-3 w-full px-2.5 py-2 rounded-xl bg-bg-secondary hover:bg-bg-secondary/90 border border-border/70 hover:border-brand focus-within:border-brand transition-all cursor-pointer group"
                >
                  {/* Highlighted Left Purple Button */}
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation()
                      openExpirationPicker()
                    }}
                    className="w-9 h-9 rounded-lg bg-brand hover:bg-brand-hover text-white flex items-center justify-center transition-all cursor-pointer shrink-0 shadow-sm"
                    title={t('poll.openPicker')}
                  >
                    <Calendar size={17} />
                  </button>

                  <div className="flex-1 min-w-0">
                    <span className="text-xs font-semibold text-text-primary block">
                      {formatExpirationDisplay(expiresAt)}
                    </span>
                    <span className="text-[10px] text-text-muted">
                      {t('poll.changeEnd')}
                    </span>
                  </div>

                  <ChevronDown size={16} className="text-text-muted group-hover:text-text-primary transition-colors shrink-0 mr-1" />

                  {/* Native input hidden and triggered via ref */}
                  <input
                    ref={expirationInputRef}
                    type="datetime-local"
                    value={expiresAt}
                    onChange={(e) => setExpiresAt(e.target.value)}
                    className="sr-only"
                  />
                </div>

                {closesAfterFirst && first && (
                  <p className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-text-warning">
                    <AlertCircle size={13} className="shrink-0" />
                    <span>{t('poll.closesAfterFirst', { when: formatWhen(first.toISOString(), dateLocale()) })}</span>
                    <button type="button" onClick={() => setExpiresAt(closeBefore(first))} className="font-bold underline cursor-pointer">
                      {t('poll.closeBeforeFirst')}
                    </button>
                  </p>
                )}

                {/* Quick preset expiration pills */}
                <div className="flex flex-wrap gap-1.5 pt-2">
                  {[
                    { label: t('poll.hours', { count: 24 }), hours: 24 },
                    { label: t('poll.days', { count: 3 }), hours: 72 },
                    { label: t('poll.days', { count: 7 }), hours: 168 },
                    { label: t('poll.days', { count: 14 }), hours: 336 },
                    { label: t('poll.months', { count: 1 }), hours: 720 },
                  ].map((preset) => (
                    <button
                      key={preset.label}
                      type="button"
                      onClick={() => {
                        const d = new Date()
                        d.setHours(d.getHours() + preset.hours)
                        setExpiresAt(toLocalInput(d))
                      }}
                      className="text-[11px] px-2.5 py-1 rounded-full bg-bg-secondary hover:bg-bg-surface text-text-secondary hover:text-white border border-border transition-colors cursor-pointer"
                    >
                      {preset.label}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            {/* Action Button */}
            <div className="pt-2">
              <button
                type="submit"
                disabled={submitting}
                className="w-full py-3 px-4 rounded-full bg-brand hover:bg-brand-hover text-white font-bold text-sm tracking-tight transition-all shadow-md hover:shadow-lg cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed"
              >
                {t(submitting ? 'poll.creating' : 'chat.createPoll')}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
