/**
 * The backup of encrypted messages, in Settings › Sessions under end-to-end encryption
 * (docs/e2ee.md §15): turn it on, see how much it holds, make a new recovery key, turn it
 * off; and in a browser that cannot read the account's backup yet, type the recovery key.
 * The native app has the same card (`views/sessions.rs`).
 */
import { useEffect, useState } from 'react'
import { KeyRound, ShieldCheck } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { BACKUP_PRIMARY, BACKUP_SECONDARY, BackupDialog, DANGER, RecoveryKeyDialog, RestoreForm } from '@/components/e2ee/BackupDialogs'
import { backupError } from '@/components/e2ee/backupError'
import { e2ee, refreshBackup, useE2eeStore } from '@/e2ee/session'
import { formatBytes } from '@/lib/uploadLimits'
import { toast } from '@/stores/toastStore'

/** How often the card asks again while records are still going up. */
const WHILE_UPLOADING_MS = 4000

export function BackupSettings() {
  const { t } = useTranslation()
  const ready = useE2eeStore((s) => s.status === 'ready')
  const backup = useE2eeStore((s) => s.backup)
  const [busy, setBusy] = useState(false)
  const [recoveryKey, setRecoveryKey] = useState<{ text: string; replaced: boolean } | null>(null)
  const [confirmingOff, setConfirmingOff] = useState(false)
  const pending = backup?.state === 'on' ? backup.pending : 0

  // Fresh when the card opens, and again now and then while something is going up.
  useEffect(() => {
    if (ready) void refreshBackup()
  }, [ready])
  useEffect(() => {
    if (pending === 0) return
    const timer = setInterval(() => void refreshBackup(), WHILE_UPLOADING_MS)
    return () => clearInterval(timer)
  }, [pending])

  if (!ready || !backup) return null

  async function act(work: () => Promise<void>) {
    setBusy(true)
    try {
      await work()
    } catch (error) {
      toast.error(backupError(t, error))
    } finally {
      setBusy(false)
      void refreshBackup()
    }
  }

  const turnOn = () =>
    act(async () => {
      const text = await e2ee()!.enableBackup()
      setRecoveryKey({ text, replaced: false })
    })
  const newKey = () =>
    act(async () => {
      const text = await e2ee()!.newRecoveryKey()
      setRecoveryKey({ text, replaced: true })
    })
  const turnOff = () =>
    act(async () => {
      await e2ee()!.disableBackup()
      setConfirmingOff(false)
      toast.success(t('e2ee.backup.turnedOff'))
    })

  const status =
    backup.state === 'on'
      ? t('e2ee.backup.hint.on', { size: formatBytes(backup.bytes), max: formatBytes(backup.maxBytes) })
      : backup.state === 'locked'
        ? t('e2ee.backup.hint.locked')
        : t('e2ee.backup.hint.off')

  return (
    <div className={`p-4 ${SETTINGS_CARD}`} data-testid="backup-settings" data-state={backup.state}>
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <p className="flex items-center gap-1.5 text-sm font-extrabold text-text-primary">
            {backup.state === 'on' ? <ShieldCheck size={15} className="text-text-success" aria-hidden /> : <KeyRound size={15} className="text-text-muted" aria-hidden />}
            {t('e2ee.backup.title')}
          </p>
          <p className="mt-0.5 text-xs text-text-muted leading-relaxed">{status}</p>
          {pending > 0 && <p className="mt-1 text-xs text-text-secondary">{t('e2ee.backup.uploading', { count: pending })}</p>}
        </div>
        {backup.state === 'off' && (
          <button type="button" disabled={busy} onClick={() => void turnOn()} className={`shrink-0 ${BACKUP_PRIMARY}`} data-testid="backup-on">
            {t('e2ee.backup.turnOn')}
          </button>
        )}
      </div>

      {backup.state === 'on' && (
        <div className="mt-3 flex flex-wrap gap-2">
          <button type="button" disabled={busy} onClick={() => void newKey()} className={BACKUP_SECONDARY} data-testid="backup-new-key">
            {t('e2ee.backup.newKey')}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => setConfirmingOff(true)}
            className="h-9 rounded-lg border border-danger/60 px-4 text-sm font-semibold text-danger hover:bg-danger hover:text-white cursor-pointer disabled:opacity-60"
            data-testid="backup-off"
          >
            {t('e2ee.backup.turnOff')}
          </button>
        </div>
      )}

      {backup.state === 'locked' && (
        <RestoreForm
          extra={
            <button type="button" onClick={() => setConfirmingOff(true)} className="mr-auto text-xs font-semibold text-text-link hover:underline cursor-pointer">
              {t('e2ee.backup.lostKey')}
            </button>
          }
        />
      )}

      <BackupDialog
        open={confirmingOff}
        onClose={() => !busy && setConfirmingOff(false)}
        icon={<KeyRound size={17} className="text-danger" aria-hidden />}
        title={t('e2ee.backup.off.title')}
        body={t('e2ee.backup.off.body')}
        testId="backup-off-confirm"
      >
        <div className="mt-5 flex justify-end gap-2">
          <button type="button" disabled={busy} onClick={() => setConfirmingOff(false)} className={BACKUP_SECONDARY}>
            {t('common.cancel')}
          </button>
          <button type="button" disabled={busy} onClick={() => void turnOff()} className={DANGER} data-testid="backup-off-yes">
            {t('e2ee.backup.turnOff')}
          </button>
        </div>
      </BackupDialog>

      <RecoveryKeyDialog recoveryKey={recoveryKey?.text ?? null} replaced={recoveryKey?.replaced} onDone={() => setRecoveryKey(null)} />
    </div>
  )
}
