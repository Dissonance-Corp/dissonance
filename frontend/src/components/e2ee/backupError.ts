import type { TFunction } from 'i18next'

/** What a failed backup call says to the person. */
export function backupError(t: TFunction, error: unknown): string {
  switch ((error as { code?: string } | null)?.code) {
    case 'WrongRecoveryKey':
      return t('e2ee.backup.wrongKey')
    case 'BackupExists':
      return t('e2ee.backup.error.exists')
    case 'NoBackup':
      return t('e2ee.backup.error.noBackup')
    case 'BackupFull':
      return t('e2ee.backup.error.full')
    default:
      return t('e2ee.backup.error.generic')
  }
}
