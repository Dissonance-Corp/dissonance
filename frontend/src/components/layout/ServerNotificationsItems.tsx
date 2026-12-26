/**
 * The notification entries of a server's right-click menu: silence it for a while (or turn it
 * back on), and "Notification settings": what it notifies of, @everyone, events, the phone.
 */
import type { ReactNode } from 'react'
import * as ContextMenu from '@radix-ui/react-context-menu'
import { Bell, BellOff, BellRing, Check, ChevronRight } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { defaultServerNotifications, type NotificationLevel, type ServerChoices } from '@/lib/focus'
import { formatMuteLeft } from '@/lib/roomTime'
import { useFocusStore } from '@/stores/focusStore'
import { toast } from '@/stores/toastStore'

const CONTENT =
  'z-[90] min-w-[208px] rounded-[14px] border border-bg-surface bg-bg-column p-1.5 text-text-normal shadow-[0_18px_44px_rgba(0,0,0,0.6)] outline-none'
const ITEM =
  'flex min-h-8 cursor-pointer select-none items-center gap-2.5 rounded-lg px-2.5 py-1 text-[12.5px] font-semibold outline-none data-[highlighted]:bg-bg-surface data-[state=open]:bg-bg-surface'
const SEPARATOR = 'my-1.5 mx-1 h-px bg-line'
const ICON = 'shrink-0 text-text-muted'

const MINUTE = 60_000
const HOUR = 60 * MINUTE

/** Label (translation key) and length; null = until turned back on. */
const DURATIONS: [string, number | null][] = [
  ['rail.muteFor.15m', 15 * MINUTE],
  ['rail.muteFor.1h', HOUR],
  ['rail.muteFor.3h', 3 * HOUR],
  ['rail.muteFor.8h', 8 * HOUR],
  ['rail.muteFor.24h', 24 * HOUR],
  ['rail.muteFor.always', null],
]

const LEVELS: [NotificationLevel, string][] = [
  ['all', 'chat.level.all'],
  ['mentions', 'chat.level.mentions'],
  ['none', 'chat.level.none'],
]

function Label({ text, hint }: { text: string; hint?: string }) {
  return (
    <span className="min-w-0 flex-1">
      <span className="block">{text}</span>
      {hint && <span className="block text-[11px] font-medium text-text-muted">{hint}</span>}
    </span>
  )
}

function Mark({ on, round }: { on: boolean; round?: boolean }) {
  return (
    <span
      aria-hidden
      className={`flex size-4 shrink-0 items-center justify-center border-2 ${round ? 'rounded-full' : 'rounded-[5px]'} ${
        on ? 'border-brand bg-brand' : 'border-border'
      }`}
    >
      {on && (round ? <span className="size-1.5 rounded-full bg-white" /> : <Check size={11} strokeWidth={4} className="text-white" />)}
    </span>
  )
}

function Submenu({ icon, label, hint, children }: { icon: ReactNode; label: string; hint?: string; children: ReactNode }) {
  return (
    <ContextMenu.Sub>
      <ContextMenu.SubTrigger className={ITEM}>
        {icon}
        <Label text={label} hint={hint} />
        <ChevronRight size={13} className={ICON} aria-hidden />
      </ContextMenu.SubTrigger>
      <ContextMenu.Portal>
        <ContextMenu.SubContent className={CONTENT} sideOffset={6} alignOffset={-6} collisionPadding={8}>
          {children}
        </ContextMenu.SubContent>
      </ContextMenu.Portal>
    </ContextMenu.Sub>
  )
}

export function ServerNotificationsItems({ serverId }: { serverId: string }) {
  const { t } = useTranslation()
  const settings = useFocusStore((s) => s.servers[serverId]) ?? defaultServerNotifications(serverId)
  const { muteServerFor, unmuteServer, updateServer } = useFocusStore.getState()

  const done = (ok: boolean) => {
    if (!ok) toast.error(t('chat.levelFailed'), t('common.tryAgainSentence'))
  }
  const save = async (choices: Partial<ServerChoices>) => done(await updateServer(serverId, choices))
  const left = settings.mutedUntil ? formatMuteLeft(Date.parse(settings.mutedUntil) - Date.now()) : null

  // The menu stays open: more than one can be changed.
  const toggles: { label: string; on: boolean; change: (on: boolean) => Partial<ServerChoices> }[] = [
    { label: 'rail.notif.suppressEveryone', on: settings.suppressEveryone, change: (on) => ({ suppressEveryone: on }) },
    { label: 'rail.notif.muteEvents', on: settings.muteEvents, change: (on) => ({ muteEvents: on }) },
    { label: 'rail.notif.mobilePush', on: settings.mobilePush, change: (on) => ({ mobilePush: on }) },
  ]

  return (
    <>
      {settings.muted ? (
        <ContextMenu.Item className={ITEM} onSelect={async () => done(await unmuteServer(serverId))}>
          <BellRing size={15} className={ICON} aria-hidden />
          <Label text={t('rail.unmuteServer')} hint={left ? t('rail.mutedLeft', { left }) : t('rail.mutedAlways')} />
        </ContextMenu.Item>
      ) : (
        <Submenu icon={<BellOff size={15} className={ICON} aria-hidden />} label={t('rail.muteServer')}>
          {DURATIONS.map(([label, ms]) => (
            <ContextMenu.Item key={label} className={ITEM} onSelect={async () => done(await muteServerFor(serverId, ms))}>
              {t(label)}
            </ContextMenu.Item>
          ))}
        </Submenu>
      )}
      <Submenu
        icon={<Bell size={15} className={ICON} aria-hidden />}
        label={t('rail.notifications')}
        hint={t(LEVELS.find(([level]) => level === settings.level)![1])}
      >
        <ContextMenu.RadioGroup value={settings.level}>
          {LEVELS.map(([level, label]) => (
            <ContextMenu.RadioItem
              key={level}
              value={level}
              className={ITEM}
              onSelect={(e) => {
                e.preventDefault()
                if (level !== settings.level) void save({ level })
              }}
            >
              <Label text={t(label)} />
              <Mark on={level === settings.level} round />
            </ContextMenu.RadioItem>
          ))}
        </ContextMenu.RadioGroup>
        <ContextMenu.Separator className={SEPARATOR} />
        {toggles.map(({ label, on, change }, i) => (
          <div key={label} role="none">
            {i === toggles.length - 1 && <ContextMenu.Separator className={SEPARATOR} />}
            <ContextMenu.CheckboxItem
              className={ITEM}
              checked={on}
              onSelect={(e) => {
                e.preventDefault()
                void save(change(!on))
              }}
            >
              <Label text={t(label)} />
              <Mark on={on} />
            </ContextMenu.CheckboxItem>
          </div>
        ))}
      </Submenu>
    </>
  )
}
