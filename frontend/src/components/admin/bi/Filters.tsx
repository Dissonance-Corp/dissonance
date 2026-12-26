import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import * as Popover from '@radix-ui/react-popover'
import { Check, ChevronDown, Search, Server } from 'lucide-react'
import { useServerSearch } from '@/hooks/useAnalyticsReport'
import { clampRange, isIsoDate, presetOf, presetRange, PRESETS, today, type PresetId } from '@/lib/biPeriod'

export interface BiServer {
  id: string
  name: string
}

const FIELD =
  'h-8 rounded-md border border-line bg-bg-primary px-2.5 text-xs font-semibold text-text-normal hover:text-text-primary cursor-pointer'

/**
 * The server filter: a search box, not a list of every server (there may be thousands). The
 * server answers with the 20 best matches, the most active first.
 */
export function ServerFilter({ value, onChange }: { value: BiServer | null; onChange: (s: BiServer | null) => void }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const [text, setText] = useState('')
  const [query, setQuery] = useState('')
  // Ask once the typing pauses.
  useEffect(() => {
    const timer = setTimeout(() => setQuery(text.trim()), 250)
    return () => clearTimeout(timer)
  }, [text])
  const results = useServerSearch(query, open)

  const pick = (s: BiServer | null) => {
    onChange(s)
    setOpen(false)
    setText('')
  }

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button type="button" className={`${FIELD} flex max-w-[240px] items-center gap-1.5`} aria-label={t('analytics.bi.server')} data-testid="bi-server-filter">
          <Server size={13} className="shrink-0 text-text-muted" aria-hidden />
          <span className="truncate">{value?.name ?? t('analytics.bi.allServers')}</span>
          <ChevronDown size={13} className="shrink-0 text-text-muted" aria-hidden />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content align="start" sideOffset={6} className="z-50 w-72 rounded-lg border border-border bg-bg-surface p-2 shadow-2xl">
          <label className="flex items-center gap-2 rounded-md border border-line bg-bg-primary px-2">
            <Search size={13} className="text-text-muted" aria-hidden />
            <input
              autoFocus
              value={text}
              onChange={(e) => setText(e.target.value)}
              placeholder={t('analytics.bi.searchServer')}
              aria-label={t('analytics.bi.searchServer')}
              className="h-8 min-w-0 flex-1 bg-transparent text-sm text-text-primary outline-none placeholder:text-text-muted"
            />
          </label>
          <ul className="mt-2 max-h-64 overflow-y-auto" role="listbox" aria-label={t('analytics.bi.server')}>
            <Option selected={value === null} onSelect={() => pick(null)} label={t('analytics.bi.allServers')} />
            {(results.data ?? []).map((s) => (
              <Option key={s.id} selected={value?.id === s.id} onSelect={() => pick({ id: s.id, name: s.name })} label={s.name} />
            ))}
          </ul>
          {results.data && results.data.length === 0 && query !== '' && (
            <p className="px-2 py-2 text-xs text-text-muted">{t('analytics.bi.noServerFound')}</p>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

function Option({ label, selected, onSelect }: { label: string; selected: boolean; onSelect: () => void }) {
  return (
    <li role="option" aria-selected={selected}>
      <button
        type="button"
        onClick={onSelect}
        className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm text-text-normal hover:bg-bg-active hover:text-text-primary cursor-pointer"
      >
        <Check size={14} strokeWidth={3} className={selected ? 'text-text-primary' : 'invisible'} aria-hidden />
        <span className="truncate">{label}</span>
      </button>
    </li>
  )
}

/** The period: the usual ranges in one tap, or two dates. */
export function PeriodFilter({ from, to, onChange }: { from: string; to: string; onChange: (r: { from: string; to: string }) => void }) {
  const { t } = useTranslation()
  const preset = presetOf(from, to)
  const [custom, setCustom] = useState(preset === null)
  const max = today()

  const choose = (p: PresetId) => {
    setCustom(false)
    onChange(presetRange(p))
  }
  const setDate = (which: 'from' | 'to', value: string) => {
    if (!isIsoDate(value)) return
    onChange(clampRange(which === 'from' ? value : from, which === 'to' ? value : to))
  }

  return (
    <div className="flex flex-wrap items-center gap-2">
      <div role="radiogroup" aria-label={t('analytics.period')} className="flex max-w-full overflow-x-auto rounded-md border border-line bg-bg-primary p-0.5">
        {PRESETS.map((p) => (
          <Segment key={p} selected={!custom && preset === p} onClick={() => choose(p)} label={t(`analytics.bi.preset.${p}`)} />
        ))}
        <Segment selected={custom || preset === null} onClick={() => setCustom(true)} label={t('analytics.bi.preset.custom')} />
      </div>
      {(custom || preset === null) && (
        <div className="flex items-center gap-1.5 text-xs text-text-muted">
          <label className="flex items-center gap-1.5">
            {t('analytics.bi.from')}
            <input type="date" value={from} max={to} onChange={(e) => setDate('from', e.target.value)} className={`${FIELD} [color-scheme:inherit]`} />
          </label>
          <label className="flex items-center gap-1.5">
            {t('analytics.bi.to')}
            <input type="date" value={to} min={from} max={max} onChange={(e) => setDate('to', e.target.value)} className={`${FIELD} [color-scheme:inherit]`} />
          </label>
        </div>
      )}
    </div>
  )
}

function Segment({ label, selected, onClick }: { label: string; selected: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      onClick={onClick}
      className={`h-7 shrink-0 whitespace-nowrap rounded px-2.5 text-xs font-semibold transition-colors cursor-pointer ${
        selected ? 'bg-brand text-white' : 'text-text-secondary hover:text-text-primary'
      }`}
    >
      {label}
    </button>
  )
}
