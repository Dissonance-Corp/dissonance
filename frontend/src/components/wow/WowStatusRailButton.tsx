import { useEffect, useRef, useState } from 'react'
import { ExternalLink } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useAuth } from '@/hooks/useAuth'
import { useWowForeverStatus } from '@/hooks/useWowForeverStatus'
import { cameBack, WOW_STATUS_COLOR, type WowServerStatus } from '@/lib/wowForeverStatus'
import { playSound } from '@/lib/soundEffects'
import { WowForeverIcon } from './WowIcons'
import { WowBackDialog } from './WowBackDialog'

/**
 * WoW Forever's status in the rail's menu (only with Settings > Games > "status do WoW Forever"
 * on): `WowStatusWatcher` stays mounted and, when the servers come back, plays a sound, shows a
 * popup and, with the window hidden, a system notification; `WowStatusMenuItem` is the menu's
 * row (the game's icon, a dot for whether its servers are up); `WowStatusPanel` shows each ruleset.
 */
export function WowStatusWatcher() {
  const { currentUser } = useAuth()
  return currentUser?.showWowStatus === true ? <Watcher /> : null
}

function Watcher() {
  const { t } = useTranslation()
  const { data } = useWowForeverStatus(true)
  const [back, setBack] = useState(false)
  const before = useRef<WowServerStatus | undefined>(undefined)

  useEffect(() => {
    if (!data) return
    if (cameBack(before.current, data.status)) {
      playSound('reconnected')
      setBack(true)
      if ('Notification' in window && Notification.permission === 'granted' && document.hidden) {
        new Notification(t('wowStatus.back.title'), { body: t('wowStatus.back.body'), tag: 'wow-forever-back' })
      }
    }
    before.current = data.status
  }, [data, t])

  return back ? <WowBackDialog status={data} onClose={() => setBack(false)} /> : null
}

/** The menu's row; `onOpen` shows the panel. Nothing with the setting off. */
export function WowStatusMenuItem({ onOpen, className }: { onOpen: () => void; className: string }) {
  const { currentUser } = useAuth()
  const { t } = useTranslation()
  const { data } = useWowForeverStatus(currentUser?.showWowStatus === true)
  if (currentUser?.showWowStatus !== true) return null
  const status: WowServerStatus = data?.status ?? 'unknown'
  return (
    <button type="button" role="menuitem" onClick={onOpen} data-testid="rail-wow-status" className={className}>
      <WowForeverIcon size={16} className={status === 'offline' ? 'grayscale opacity-70' : ''} />
      <span className="flex-1 truncate text-left">{t('wowStatus.label', { status: t(`wowStatus.${status}`) })}</span>
      <span className="w-2 h-2 rounded-full shrink-0" style={{ background: WOW_STATUS_COLOR[status] }} data-status={status} />
    </button>
  )
}

/** Each ruleset, the official tracker and "hide" (turns the setting off). */
export function WowStatusPanel({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation()
  const { updateUser } = useAuth()
  const { data } = useWowForeverStatus(true)
  const status: WowServerStatus = data?.status ?? 'unknown'
  const checked = data?.checkedAt
    ? data.checkedAt.toLocaleTimeString(i18n.language, { hour: '2-digit', minute: '2-digit' })
    : null

  return (
    <>
      <div className="flex items-center gap-3">
        <WowForeverIcon size={32} />
        <div className="min-w-0 flex-1">
          <div className="flex items-center justify-between gap-2">
            <p className="text-sm font-extrabold">{t('wowStatus.title')}</p>
            <StatusPill status={status} />
          </div>
          <p className="text-xs text-text-secondary">{t(`wowStatus.headline.${status}`)}</p>
        </div>
      </div>

      {data && data.rulesets.length > 0 && (
        <div className="mt-3.5">
          <p className="text-[11px] font-extrabold uppercase tracking-wider text-text-muted">{t('wowStatus.rulesets')}</p>
          <ul className="mt-1.5 space-y-0.5">
            {data.rulesets.map((r) => (
              <li key={r.id} className="flex items-center justify-between gap-3 rounded-md px-2 py-1.5 bg-bg-rail/60 text-[13px]">
                <span className="truncate">{r.name}</span>
                <span className="flex items-center gap-1.5 shrink-0 text-text-secondary text-xs font-bold">
                  <span className="w-2 h-2 rounded-full" style={{ background: WOW_STATUS_COLOR[r.status] }} />
                  {t(`wowStatus.${r.status}`)}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}

      <a
        href={data?.trackerUrl ?? 'https://worldofwarcraft.blizzard.com/en-us/forever/us/server-status'}
        target="_blank"
        rel="noopener noreferrer"
        className="mt-3.5 flex items-center gap-1.5 text-xs font-bold text-text-link hover:underline"
      >
        <ExternalLink size={13} />
        {t('wowStatus.official')}
      </a>
      <div className="mt-2.5 flex items-center justify-between gap-2 text-[11px] text-text-muted">
        <span>
          {checked ? t('wowStatus.checked', { time: checked }) : t('wowStatus.source')}
        </span>
        <button
          type="button"
          onClick={() => {
            onClose()
            void updateUser({ showWowStatus: false })
          }}
          className="font-bold hover:text-text-primary cursor-pointer"
        >
          {t('wowStatus.hide')}
        </button>
      </div>
    </>
  )
}

function StatusPill({ status }: { status: WowServerStatus }) {
  const { t } = useTranslation()
  const color = WOW_STATUS_COLOR[status]
  return (
    <span
      className="shrink-0 rounded-full px-2 py-0.5 text-[11px] font-extrabold uppercase tracking-wide"
      style={{ color, background: `${color}26` }}
    >
      {t(`wowStatus.${status}`)}
    </span>
  )
}
