/**
 * End-to-end encryption, in Settings › Sessions (docs/e2ee.md): the backup of encrypted
 * messages, or why encryption cannot run in this browser. Turning encryption on is in each
 * conversation (the lock in its header), as in the native app.
 */
import { useTranslation } from 'react-i18next'
import { SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { useE2eeStore } from '@/e2ee/session'
import { BackupSettings } from '@/components/settings/BackupSettings'

export function EncryptionSettings() {
  const { t } = useTranslation()
  const unavailable = useE2eeStore((s) => s.status === 'unavailable')
  const shown = useE2eeStore((s) => s.status === 'ready' && s.backup !== null)
  if (!unavailable && !shown) return null

  return (
    <section className="mt-6" data-testid="e2ee-settings">
      <h3 className="mb-2 text-[11px] font-extrabold uppercase tracking-[0.1em] text-text-muted">{t('e2ee.settings.section')}</h3>
      {unavailable ? <p className={`p-4 text-xs text-text-warning ${SETTINGS_CARD}`}>{t('e2ee.error.unavailable')}</p> : <BackupSettings />}
    </section>
  )
}
