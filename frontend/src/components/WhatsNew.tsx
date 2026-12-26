/**
 * "Novidades": what changed since this person last looked, once after an update, and again
 * from the profile menu. The releases and when they show: `lib/whatsNew`.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { Sparkles, Wrench, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useWhatsNewStore, type Release, type ReleaseItem } from '@/lib/whatsNew'

export function WhatsNew() {
  const { t } = useTranslation()
  const { shown, close } = useWhatsNewStore()
  if (shown.length === 0) return null
  return (
    <Dialog.Root open onOpenChange={(open) => !open && close()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[80] bg-black/70" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed z-[80] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 flex w-[min(94vw,30rem)] max-h-[88dvh] flex-col overflow-hidden rounded-[18px] bg-bg-column shadow-[0_0_0_1px_#2B2D33,0_24px_60px_rgba(0,0,0,.5)] outline-none text-text-primary"
          data-testid="whats-new"
        >
          <div className="flex items-center gap-3 border-b border-line p-4" style={{ background: 'radial-gradient(120% 140% at 0% 0%, #7667F533, transparent 60%)' }}>
            <span className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-brand/20 text-brand">
              <Sparkles size={20} aria-hidden />
            </span>
            <div className="min-w-0 flex-1">
              <Dialog.Title className="text-[16px] font-black leading-tight">{t('whatsNew.title')}</Dialog.Title>
              <p className="mt-0.5 text-[12px] text-text-muted">{t('whatsNew.subtitle')}</p>
            </div>
            <Dialog.Close asChild>
              <button
                type="button"
                aria-label={t('common.close')}
                className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-bg-primary text-text-secondary hover:text-text-primary cursor-pointer"
              >
                <X size={15} />
              </button>
            </Dialog.Close>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto p-4">
            {shown.map((release) => (
              <ReleaseNotes key={release.id} release={release} dated={shown.length > 1} />
            ))}
          </div>
          <div className="flex items-center justify-between gap-4 border-t border-line p-4">
            {/* Where to find it again: easy to miss otherwise. */}
            <p className="text-[12px] leading-snug text-text-muted">{t('whatsNew.reopenHint')}</p>
            <button type="button" onClick={close} className="shrink-0 rounded-lg bg-brand px-5 py-2 text-sm font-bold text-white hover:opacity-90 cursor-pointer">
              {t('whatsNew.done')}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/** One release: what is new, then what was fixed. The day only when there is more than one. */
function ReleaseNotes({ release, dated }: { release: Release; dated: boolean }) {
  const { t, i18n } = useTranslation()
  // Noon: the day is the same in every time zone.
  const day = new Date(`${release.date}T12:00:00`).toLocaleDateString(i18n.language, { day: 'numeric', month: 'long', year: 'numeric' })
  const groups: [ReleaseItem['kind'], string][] = [
    ['new', t('whatsNew.new')],
    ['fix', t('whatsNew.fixed')],
  ]
  return (
    <section className="mb-5 last:mb-0">
      {dated && <p className="mb-2 text-[12px] font-bold text-text-secondary">{day}</p>}
      {groups.map(([kind, heading]) => {
        const items = release.items.filter((i) => i.kind === kind)
        if (items.length === 0) return null
        const Icon = kind === 'new' ? Sparkles : Wrench
        return (
          <div key={kind} className="mb-4 last:mb-0">
            <h3 className={`mb-2 text-[11px] font-extrabold uppercase tracking-wide ${kind === 'new' ? 'text-brand' : 'text-text-success'}`}>{heading}</h3>
            <ul className="space-y-2">
              {items.map((item) => (
                <li key={item.key} className="flex gap-3 rounded-xl bg-bg-primary p-3">
                  <Icon size={16} className={`mt-0.5 shrink-0 ${kind === 'new' ? 'text-brand' : 'text-text-success'}`} aria-hidden />
                  <div className="min-w-0">
                    <p className="text-sm font-bold">{t(`whatsNew.${release.id}.${item.key}.title`)}</p>
                    <p className="mt-0.5 text-[13px] leading-snug text-text-muted">{t(`whatsNew.${release.id}.${item.key}.body`)}</p>
                  </div>
                </li>
              ))}
            </ul>
          </div>
        )
      })}
    </section>
  )
}
