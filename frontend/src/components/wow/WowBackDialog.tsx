import * as Dialog from '@radix-ui/react-dialog'
import { useTranslation } from 'react-i18next'
import { WOW_STATUS_COLOR, type WowForeverStatus } from '@/lib/wowForeverStatus'
import { WowForeverIcon } from './WowIcons'

/**
 * "WoW Forever's servers are back" (`WowStatusWatcher` opens it when they come back, with
 * a sound): the game's icon, the realms and a key to close it. The desktop app has the same
 * popup (`views/wow_status.rs`, `back_popup`).
 */
export function WowBackDialog({ status, onClose }: { status: WowForeverStatus | undefined; onClose: () => void }) {
  const { t } = useTranslation()
  return (
    <Dialog.Root open onOpenChange={(open) => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs" />
        <Dialog.Content
          data-testid="wow-back"
          className="fixed z-50 top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(400px,calc(100vw-32px))] rounded-xl border border-border bg-bg-surface p-5 text-text-primary shadow-2xl outline-none"
        >
          <div className="flex flex-col items-center text-center">
            <div className="relative">
              <WowForeverIcon size={64} />
              <span
                className="absolute -bottom-1 -right-1 w-5 h-5 rounded-full border-[3px] border-bg-surface"
                style={{ background: WOW_STATUS_COLOR.online }}
              />
            </div>
            <Dialog.Title className="mt-3.5 text-lg font-extrabold">{t('wowStatus.back.title')}</Dialog.Title>
            <Dialog.Description className="mt-1.5 text-[13px] text-text-secondary">{t('wowStatus.back.body')}</Dialog.Description>
          </div>
          {status && status.rulesets.length > 0 && (
            <ul className="mt-3.5 space-y-0.5">
              {status.rulesets.map((r) => (
                <li key={r.id} className="flex items-center justify-between gap-3 rounded-md px-2.5 py-1.5 bg-bg-rail/60 text-[13px]">
                  <span className="truncate">{r.name}</span>
                  <span className="flex items-center gap-1.5 shrink-0 text-text-secondary text-xs font-bold">
                    <span className="w-2 h-2 rounded-full" style={{ background: WOW_STATUS_COLOR[r.status] }} />
                    {t(`wowStatus.${r.status}`)}
                  </span>
                </li>
              ))}
            </ul>
          )}
          <Dialog.Close asChild>
            <button
              type="button"
              className="mt-4.5 h-9 w-full rounded-lg bg-brand text-sm font-bold text-white hover:bg-brand-hover transition-colors cursor-pointer"
            >
              {t('wowStatus.back.ok')}
            </button>
          </Dialog.Close>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
