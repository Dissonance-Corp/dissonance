/**
 * The passphrase of an encrypted voice channel (docs/e2ee.md §2, "Calls"), from the
 * channel's menu: everyone in the call types the same one. The native app has the same
 * dialog (`views/call.rs`, `key_dialog`).
 */
import { useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { Lock } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { setCallKey, useCallKeys } from '@/lib/callKeys'
import { rejoinWithNewKey } from '@/hooks/useVoice'
import { toast } from '@/stores/toastStore'

export function PassphraseDialog({
  channelId,
  channelName,
  open,
  onClose,
}: {
  channelId: string
  channelName: string
  open: boolean
  onClose: () => void
}) {
  const { t } = useTranslation()
  const hasKey = useCallKeys((s) => s.channels.has(channelId))
  const [draft, setDraft] = useState('')
  const [busy, setBusy] = useState(false)

  async function save(passphrase: string | null) {
    setBusy(true)
    try {
      await setCallKey(channelId, passphrase)
      toast.success(t(passphrase ? 'core.e2eeKeySaved' : 'core.e2eeKeyRemoved'))
      setDraft('')
      onClose()
      // In that call right now: joined again, so it takes effect.
      rejoinWithNewKey(channelId)
    } catch {
      toast.error(t('call.passphraseNotSaved'))
    } finally {
      setBusy(false)
    }
  }

  const typed = draft.trim()
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && !busy && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,28rem)] rounded-2xl border border-border bg-bg-primary p-6 text-text-primary shadow-2xl outline-none"
          data-testid="call-passphrase"
        >
          <Dialog.Title className="flex items-center gap-2 text-xl font-bold">
            <Lock size={20} className="text-text-success" aria-hidden />
            {t('call.encryptTitle', { channel: channelName.replace(/^#/, '') })}
          </Dialog.Title>
          <Dialog.Description className="mt-2 text-sm leading-relaxed text-text-muted">{t('call.encryptBody')}</Dialog.Description>
          <form
            className="mt-4"
            onSubmit={(e) => {
              e.preventDefault()
              if (typed) void save(typed)
            }}
          >
            <label htmlFor="call-passphrase-input" className="block text-[11px] font-bold uppercase tracking-wide text-text-faint">
              {t('call.passphrase')}
            </label>
            <input
              id="call-passphrase-input"
              type="password"
              autoFocus
              autoComplete="off"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder={t(hasKey ? 'call.newPassphrase' : 'call.passphrase')}
              className="mt-1 h-10 w-full rounded-lg border border-bg-surface bg-bg-field px-3 text-sm text-text-primary outline-none focus:border-brand"
              data-testid="call-passphrase-input"
            />
            {typed.length > 0 && [...typed].length < 12 && <p className="mt-1 text-xs text-text-warning">{t('call.passphraseWeak')}</p>}
            <p className="mt-1 text-xs text-text-faint">{t('call.passphraseStoredBrowser')}</p>
            <div className="mt-5 flex items-center gap-2">
              {hasKey && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void save(null)}
                  className="h-9 rounded-lg px-3 text-sm font-semibold text-text-danger hover:bg-text-danger/12 cursor-pointer disabled:opacity-60"
                  data-testid="call-passphrase-remove"
                >
                  {t('call.remove')}
                </button>
              )}
              <button
                type="button"
                disabled={busy}
                onClick={onClose}
                className="ml-auto h-9 rounded-lg bg-bg-surface px-4 text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer disabled:opacity-60"
              >
                {t('common.cancel')}
              </button>
              <button
                type="submit"
                disabled={busy || !typed}
                className="h-9 rounded-lg bg-brand px-4 text-sm font-bold text-white hover:opacity-90 cursor-pointer disabled:opacity-60 disabled:cursor-default"
                data-testid="call-passphrase-save"
              >
                {t('common.save')}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
