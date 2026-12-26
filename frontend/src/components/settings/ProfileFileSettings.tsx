import { useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import * as Dialog from '@radix-ui/react-dialog'
import { Check, Download, Upload, X } from 'lucide-react'
import { toast } from '@/stores/toastStore'
import {
  applyProfile,
  buildProfile,
  downloadProfile,
  parseProfile,
  profileSections,
  PROFILE_MAX_BYTES,
  type ProfileFile,
  type ProfileSection,
} from '@/lib/profileFile'

/**
 * "Seu Dissonance num arquivo" (desktop app: `views/profile_file.rs`): saves the way the app is
 * set up to a `.json` and brings one back, after saying what it will change. All in the browser.
 */
export function ProfileFileSettings() {
  const { t } = useTranslation()
  const input = useRef<HTMLInputElement>(null)
  const [pending, setPending] = useState<ProfileFile | null>(null)
  const [busy, setBusy] = useState(false)

  async function exportIt() {
    setBusy(true)
    try {
      downloadProfile(await buildProfile())
      toast.success(t('profileFile.exported'))
    } catch {
      toast.error(t('profileFile.exportFailed'))
    } finally {
      setBusy(false)
    }
  }

  async function read(file: File) {
    if (file.size > PROFILE_MAX_BYTES) return toast.error(t('profileFile.importFailed'), t('profileFile.tooBig'))
    const parsed = parseProfile(await file.text())
    if (typeof parsed === 'string' || profileSections(parsed).length === 0) {
      return toast.error(t('profileFile.importFailed'), t(parsed === 'tooBig' ? 'profileFile.tooBig' : 'profileFile.notAProfile'))
    }
    setPending(parsed)
  }

  async function importIt() {
    if (!pending) return
    setBusy(true)
    const { failedSounds } = await applyProfile(pending)
    setBusy(false)
    setPending(null)
    if (failedSounds > 0) toast.warning(t('profileFile.imported'), t('profileFile.soundsFailed', { count: failedSounds }))
    else toast.success(t('profileFile.imported'))
  }

  const line = (p: ProfileFile, s: ProfileSection) =>
    s === 'themes'
      ? t('profileFile.section.themes', { count: p.themes?.length ?? 0 })
      : s === 'sounds'
        ? t('profileFile.section.sounds', { count: Object.keys(p.sounds?.custom ?? {}).length })
        : t(`profileFile.section.${s}`)

  return (
    <div className="mt-6 rounded-xl border border-line bg-bg-column p-4 space-y-3" data-testid="profile-file">
      <p className="text-xs font-extrabold uppercase tracking-wider text-text-muted">{t('profileFile.title')}</p>
      <p className="text-xs text-text-muted leading-relaxed">{t('profileFile.hint')}</p>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={() => void exportIt()}
          className="h-9 px-4 rounded-lg bg-brand hover:bg-brand-hover text-white text-sm font-bold inline-flex items-center gap-2 transition-colors cursor-pointer disabled:opacity-60"
        >
          <Download size={15} />
          {t('profileFile.export')}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => input.current?.click()}
          className="h-9 px-4 rounded-lg bg-bg-surface hover:bg-bg-secondary text-text-primary text-sm font-semibold inline-flex items-center gap-2 border border-line transition-colors cursor-pointer disabled:opacity-60"
        >
          <Upload size={15} />
          {t('profileFile.import')}
        </button>
        <input
          ref={input}
          type="file"
          accept="application/json,.json"
          className="hidden"
          data-testid="profile-file-input"
          onChange={(e) => {
            const file = e.target.files?.[0]
            e.target.value = ''
            if (file) void read(file)
          }}
        />
      </div>

      <Dialog.Root open={pending !== null} onOpenChange={(open) => !open && !busy && setPending(null)}>
        <Dialog.Portal>
          {/* Over the settings window (z-[70]), like the other dialogs opened from it. */}
          <Dialog.Overlay className="fixed inset-0 bg-black/75 z-[95]" />
          <Dialog.Content
            data-testid="profile-import"
            className="fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-[calc(100%-2rem)] max-w-md bg-bg-primary text-text-primary rounded-2xl border border-border p-6 shadow-2xl z-[96] focus:outline-none"
          >
            <div className="flex items-center gap-2.5">
              <div className="w-8 h-8 rounded-lg bg-brand/20 text-brand flex items-center justify-center">
                <Upload size={17} />
              </div>
              <Dialog.Title className="text-lg font-bold">{t('profileFile.confirmTitle')}</Dialog.Title>
              <Dialog.Close
                className="ml-auto p-1.5 rounded-lg text-text-muted hover:text-text-primary hover:bg-bg-surface cursor-pointer"
                aria-label={t('common.close')}
              >
                <X size={18} />
              </Dialog.Close>
            </div>
            {pending?.app && (
              <p className="mt-3 text-xs text-text-muted">{t(pending.app === 'web' ? 'profileFile.fromWeb' : 'profileFile.fromDesktop')}</p>
            )}
            <Dialog.Description className="mt-2 text-sm text-text-secondary">{t('profileFile.confirmBody')}</Dialog.Description>
            <ul className="mt-2 space-y-1.5">
              {pending &&
                profileSections(pending).map((s) => (
                  <li key={s} className="flex items-center gap-2 text-sm text-text-primary">
                    <Check size={14} className="shrink-0 text-brand" />
                    {line(pending, s)}
                  </li>
                ))}
            </ul>
            <div className="mt-5 flex justify-end gap-2">
              <Dialog.Close className="h-9 px-4 rounded-lg text-sm font-semibold text-text-secondary hover:text-text-primary hover:bg-bg-surface cursor-pointer">
                {t('common.cancel')}
              </Dialog.Close>
              <button
                type="button"
                disabled={busy}
                onClick={() => void importIt()}
                className="h-9 px-4 rounded-lg bg-brand hover:bg-brand-hover text-white text-sm font-bold cursor-pointer disabled:opacity-60"
              >
                {t('profileFile.confirm')}
              </button>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </div>
  )
}
