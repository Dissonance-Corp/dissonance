/**
 * Buttons in a text channel's header: show/hide the member list, and the channel's
 * notification menu (silence it for a while or until turned back on, and choose to
 * hear every message, only @mentions or nothing).
 */

import { useEffect, useState, type ReactNode } from 'react'
import * as Popover from '@radix-ui/react-popover'
import * as Tooltip from '@radix-ui/react-tooltip'
import { AtSign, Bell, BellOff, Users } from 'lucide-react'
import { useUIStore } from '@/stores/uiStore'
import { useChannelLevel, useFocusStore } from '@/stores/focusStore'
import { toast } from '@/stores/toastStore'
import type { NotificationLevel } from '@/lib/focus'
import { formatMuteLeft } from '@/lib/roomTime'
import { useTranslation } from 'react-i18next'

const MINUTE = 60_000
const HOUR = 60 * MINUTE

/** Silence options: label (translation key) and length (null = until turned back on). */
const DURATIONS: [string, number | null][] = [
  ['chat.duration.15m', 15 * MINUTE],
  ['chat.duration.1h', HOUR],
  ['chat.duration.3h', 3 * HOUR],
  ['chat.duration.8h', 8 * HOUR],
  ['chat.duration.24h', 24 * HOUR],
  ['chat.duration.always', null],
]

// Labels and hints are translation keys.
const LEVELS: { value: NotificationLevel; label: string; hint: string }[] = [
  { value: 'all', label: 'chat.level.all', hint: 'chat.level.allHint' },
  { value: 'mentions', label: 'chat.level.mentions', hint: 'chat.level.mentionsHint' },
  { value: 'none', label: 'chat.level.none', hint: 'chat.level.noneHint' },
]


function HeaderTooltip({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>{children}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content
          side="bottom"
          sideOffset={8}
          className="z-50 rounded-md border border-border bg-bg-rail px-2.5 py-1.5 text-xs font-bold text-text-primary shadow-lg"
        >
          {label}
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}

/** Desktop toggle for the member list (the panel shows from the xl breakpoint). */
export function MembersToggleButton() {
  const collapsed = useUIStore((s) => s.isMembersPanelCollapsed)
  const toggle = useUIStore((s) => s.toggleMembersPanelCollapsed)
  const { t } = useTranslation()
  const label = t(collapsed ? 'chat.showMembers' : 'chat.hideMembers')
  return (
    <Tooltip.Provider delayDuration={200}>
      <HeaderTooltip label={label}>
        <button
          type="button"
          onClick={toggle}
          aria-label={label}
          aria-pressed={!collapsed}
          className={`relative hidden xl:flex size-8 items-center justify-center rounded-lg transition-colors cursor-pointer ${
            collapsed ? 'text-text-secondary hover:bg-bg-surface hover:text-text-primary' : 'bg-brand/15 text-text-brand'
          }`}
        >
          <Users size={18} />
          {!collapsed && <span aria-hidden className="absolute bottom-[3px] left-[7px] right-[7px] h-0.5 rounded-full bg-brand" />}
        </button>
      </HeaderTooltip>
    </Tooltip.Provider>
  )
}

export function ChannelNotificationsButton({ channelId, channelName }: { channelId: string; channelName: string }) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const muted = useFocusStore((s) => Boolean(s.muted[channelId]))
  const until = useFocusStore((s) => s.mutedUntil[channelId])
  const muteFor = useFocusStore((s) => s.muteFor)
  const unmute = useFocusStore((s) => s.unmute)
  const level = useChannelLevel(channelId)
  const setLevel = useFocusStore((s) => s.setLevel)

  // Re-render every 30 s so the time left counts down.
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (!until) return
    const timer = setInterval(() => setNow(Date.now()), 30_000)
    return () => clearInterval(timer)
  }, [until])
  const left = muted ? (until ? formatMuteLeft(until - now) : '∞') : null

  async function choose(ms: number | null) {
    setOpen(false)
    if (!(await muteFor(channelId, ms))) toast.error(t('chat.muteFailed'), t('common.tryAgainSentence'))
  }

  async function chooseLevel(next: NotificationLevel) {
    if (next === level) return
    if (!(await setLevel(channelId, next))) toast.error(t('chat.levelFailed'), t('common.tryAgainSentence'))
  }

  async function turnOn() {
    setOpen(false)
    if (!(await unmute(channelId))) toast.error(t('chat.unmuteFailed'), t('common.tryAgainSentence'))
  }

  const label = muted
    ? t('chat.mutedLabel', { channel: channelName })
    : level === 'mentions'
      ? t('chat.notif.mentions')
      : level === 'none'
        ? t('chat.notif.none')
        : t('chat.notif.title')
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          aria-label={label}
          title={label}
          className={`flex h-8 items-center gap-1 rounded-lg px-2 transition-colors cursor-pointer ${
            open ? 'bg-brand/15' : 'hover:bg-bg-surface'
          } ${muted ? 'text-text-danger' : open ? 'text-text-brand' : 'text-text-secondary hover:text-text-primary'}`}
        >
          {muted || level === 'none' ? <BellOff size={18} /> : <Bell size={18} />}
          {left && <span className="text-[11px] font-extrabold tabular-nums">{left}</span>}
          {!muted && level === 'mentions' && <AtSign size={13} strokeWidth={2.6} />}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="bottom"
          align="end"
          sideOffset={8}
          collisionPadding={12}
          aria-label={t('chat.notif.title')}
          className="z-50 w-[300px] rounded-xl border border-border bg-bg-rail p-1.5 text-text-primary shadow-[0_12px_32px_rgba(0,0,0,0.55)] outline-none"
        >
          <p className="mx-2 mb-1.5 mt-1.5 text-[11px] font-bold text-text-muted">{t('chat.muteChannel', { channel: channelName })}</p>
          <div className="grid grid-cols-3 gap-1 px-1 pb-1.5">
            {DURATIONS.map(([text, ms]) => (
              <button
                key={text}
                type="button"
                onClick={() => void choose(ms)}
                className="h-[30px] rounded-[7px] border border-bg-surface bg-bg-field text-xs font-bold text-text-normal transition-colors cursor-pointer hover:border-brand hover:bg-brand hover:text-white"
              >
                {t(text)}
              </button>
            ))}
          </div>
          {muted && (
            <button
              type="button"
              onClick={() => void turnOn()}
              className="mx-1 mb-1 h-[30px] w-[calc(100%-8px)] rounded-[7px] bg-brand/15 text-xs font-bold text-text-brand transition-colors cursor-pointer hover:bg-brand/25"
            >
              {until ? t('chat.turnOnNowLeft', { left }) : t('chat.turnOnNow')}
            </button>
          )}
          <div className="mx-1.5 my-1 h-px bg-bg-surface" />
          <p className="mx-2 mb-1 mt-1 text-[11px] font-bold text-text-muted">{t('chat.notifyMeOf')}</p>
          <div role="radiogroup" aria-label={t('chat.notifyMeOf')} className="flex flex-col gap-0.5">
            {LEVELS.map((option) => {
              const on = option.value === level
              return (
                <button
                  key={option.value}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  onClick={() => void chooseLevel(option.value)}
                  className={`flex items-center gap-2.5 rounded-lg p-2 text-left transition-colors cursor-pointer ${
                    on ? 'bg-brand/12' : 'hover:bg-white/5'
                  }`}
                >
                  <span
                    aria-hidden
                    className={`flex size-3.5 shrink-0 items-center justify-center rounded-[4px] border-2 ${
                      on ? 'border-brand bg-brand' : 'border-border'
                    }`}
                  >
                    {on && <span className="size-1 rounded-[1px] bg-white" />}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block text-[13px] font-bold">{t(option.label)}</span>
                    <span className="mt-px block text-[11px] text-text-muted">{t(option.hint)}</span>
                  </span>
                </button>
              )
            })}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
