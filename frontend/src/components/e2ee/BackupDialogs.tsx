/**
 * The backup of encrypted messages (docs/e2ee.md §15): the recovery key shown once, the
 * way to type it on a new device, and the two prompts the app shows by itself, once each:
 * the offer to turn the backup on after the first encrypted conversation, and, in a browser
 * of an account that has a backup, the request for the recovery key. The settings
 * (`BackupSettings`) always have all of it.
 */
import { useState, type ReactNode } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { Check, Copy, KeyRound, ShieldCheck } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useAuth } from '@/hooks/useAuth'
import { e2ee, markPrompted, prompted, refreshBackup, useE2eeStore } from '@/e2ee/session'
import { toast } from '@/stores/toastStore'
import { backupError } from './backupError'

const PRIMARY = 'h-9 rounded-lg bg-brand px-4 text-sm font-bold text-white hover:opacity-90 cursor-pointer disabled:opacity-60 disabled:cursor-default'
const SECONDARY = 'h-9 rounded-lg bg-bg-surface px-4 text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer disabled:opacity-60'
export const DANGER = 'h-9 rounded-lg bg-danger px-4 text-sm font-bold text-white hover:opacity-90 cursor-pointer disabled:opacity-60'

/** A dialog of the backup: title with its icon, a line of explanation, the rest. */
export function BackupDialog({
  open,
  onClose,
  icon,
  title,
  body,
  testId,
  children,
}: {
  open: boolean
  /** Undefined: it only closes through its own buttons. */
  onClose?: () => void
  icon: ReactNode
  title: string
  body: string
  testId: string
  children: ReactNode
}) {
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose?.()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          onEscapeKeyDown={(e) => !onClose && e.preventDefault()}
          onPointerDownOutside={(e) => !onClose && e.preventDefault()}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,28rem)] max-h-[90dvh] overflow-y-auto rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
          data-testid={testId}
        >
          <Dialog.Title className="flex items-center gap-2 text-base font-semibold">
            {icon}
            {title}
          </Dialog.Title>
          <Dialog.Description className="mt-2 text-sm leading-relaxed text-text-secondary">{body}</Dialog.Description>
          {children}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/**
 * The recovery key, shown once, right after it was made. Closes only once the person says
 * they saved it. `replaced`: a new key, and the one before stopped working.
 */
export function RecoveryKeyDialog({ recoveryKey, replaced, onDone }: { recoveryKey: string | null; replaced?: boolean; onDone: () => void }) {
  const { t } = useTranslation()
  const [saved, setSaved] = useState(false)
  const [copied, setCopied] = useState(false)

  async function copy() {
    if (!recoveryKey) return
    try {
      await navigator.clipboard.writeText(recoveryKey)
      setCopied(true)
    } catch {
      // No clipboard here: the key is on screen to write down.
    }
  }

  function done() {
    setSaved(false)
    setCopied(false)
    onDone()
  }

  return (
    <BackupDialog
      open={recoveryKey !== null}
      icon={<KeyRound size={17} className="text-text-brand" aria-hidden />}
      title={t('e2ee.backup.key.title')}
      body={t('e2ee.backup.key.body')}
      testId="backup-key"
    >
      {replaced && <p className="mt-2 text-sm text-text-warning">{t('e2ee.backup.key.replaced')}</p>}
      <div
        className="mt-4 select-all rounded-lg border border-border bg-bg-surface px-4 py-3 text-center font-mono text-[15px] leading-7 tracking-wider"
        data-testid="backup-key-text"
      >
        {recoveryKey}
      </div>
      <button
        type="button"
        onClick={() => void copy()}
        className="mt-2 flex items-center gap-1.5 text-sm font-semibold text-text-link hover:underline cursor-pointer"
      >
        {copied ? <Check size={14} aria-hidden /> : <Copy size={14} aria-hidden />}
        {copied ? t('e2ee.backup.key.copied') : t('common.copy')}
      </button>
      <label className="mt-4 flex items-center gap-2 text-sm cursor-pointer">
        <input type="checkbox" checked={saved} onChange={(e) => setSaved(e.target.checked)} className="h-4 w-4 accent-brand" data-testid="backup-key-saved" />
        {t('e2ee.backup.key.saved')}
      </label>
      <div className="mt-5 flex justify-end">
        <button type="button" disabled={!saved} onClick={done} className={PRIMARY}>
          {t('e2ee.backup.key.done')}
        </button>
      </div>
    </BackupDialog>
  )
}

/**
 * Where the person types the recovery key. Opens the backup and says how many messages
 * came back; `onOpened` runs after that.
 */
export function RestoreForm({ onOpened, extra }: { onOpened?: () => void; extra?: ReactNode }) {
  const { t } = useTranslation()
  const [typed, setTyped] = useState('')
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState<string | null>(null)

  async function restore() {
    const client = e2ee()
    if (!client || !typed.trim()) return
    setBusy(true)
    setFailed(null)
    try {
      const count = await client.openBackup(typed)
      toast.success(t('e2ee.backup.restored', { count }))
      setTyped('')
      await refreshBackup()
      onOpened?.()
    } catch (error) {
      setFailed(backupError(t, error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form
      className="mt-3"
      onSubmit={(e) => {
        e.preventDefault()
        void restore()
      }}
    >
      <label className="block text-xs font-bold uppercase tracking-wide text-text-muted" htmlFor="backup-key-input">
        {t('e2ee.backup.keyLabel')}
      </label>
      <input
        id="backup-key-input"
        value={typed}
        onChange={(e) => setTyped(e.target.value)}
        placeholder={t('e2ee.backup.keyPlaceholder')}
        autoComplete="off"
        spellCheck={false}
        className="mt-1 h-10 w-full rounded-lg border border-bg-surface bg-bg-field px-3 font-mono text-sm text-text-primary outline-none focus:border-brand"
        data-testid="backup-key-input"
      />
      {failed && (
        <p className="mt-2 text-sm text-text-danger" role="alert">
          {failed}
        </p>
      )}
      <div className="mt-4 flex items-center justify-end gap-2">
        {extra}
        <button type="submit" disabled={busy || !typed.trim()} className={PRIMARY} data-testid="backup-restore">
          {t('e2ee.backup.restore')}
        </button>
      </div>
    </form>
  )
}

/**
 * The prompts the app shows by itself, each once per account in this browser: the offer to
 * turn the backup on, once an encrypted conversation was on screen; and, when the account
 * has a backup this browser cannot read yet, the request for the recovery key.
 */
export function BackupPrompts() {
  const { t } = useTranslation()
  const userId = useAuth().currentUser?.id
  const backup = useE2eeStore((s) => s.backup)
  const seenEncrypted = useE2eeStore((s) => s.seenEncrypted)
  // Answered in this page: no need to read the browser's storage again.
  const [answered, setAnswered] = useState<Set<string>>(new Set())
  const [busy, setBusy] = useState(false)
  const [recoveryKey, setRecoveryKey] = useState<string | null>(null)

  if (!userId) return null
  const due = (what: 'offered' | 'asked') => !answered.has(what) && !prompted(userId, what)
  const answer = (what: 'offered' | 'asked') => {
    markPrompted(userId, what)
    setAnswered((before) => new Set(before).add(what))
  }

  async function turnOn() {
    const client = e2ee()
    if (!client) return
    setBusy(true)
    try {
      setRecoveryKey(await client.enableBackup())
      answer('offered')
    } catch (error) {
      toast.error(backupError(t, error))
    } finally {
      setBusy(false)
    }
  }

  const asking = backup?.state === 'locked' && due('asked')
  const offering = !asking && backup?.state === 'off' && seenEncrypted && due('offered')
  const later = <p className="mt-3 text-xs text-text-muted">{t('e2ee.backup.later')}</p>

  return (
    <>
      <BackupDialog
        open={asking}
        onClose={() => answer('asked')}
        icon={<KeyRound size={17} className="text-text-brand" aria-hidden />}
        title={t('e2ee.backup.restoreTitle')}
        body={t('e2ee.backup.hint.locked')}
        testId="backup-ask"
      >
        <RestoreForm
          onOpened={() => answer('asked')}
          extra={
            <button type="button" onClick={() => answer('asked')} className={SECONDARY}>
              {t('e2ee.backup.notNow')}
            </button>
          }
        />
        {later}
      </BackupDialog>

      <BackupDialog
        open={offering && recoveryKey === null}
        onClose={() => !busy && answer('offered')}
        icon={<ShieldCheck size={17} className="text-text-brand" aria-hidden />}
        title={t('e2ee.backup.offer.title')}
        body={t('e2ee.backup.offer.body')}
        testId="backup-offer"
      >
        {later}
        <div className="mt-5 flex justify-end gap-2">
          <button type="button" disabled={busy} onClick={() => answer('offered')} className={SECONDARY}>
            {t('e2ee.backup.notNow')}
          </button>
          <button type="button" disabled={busy} onClick={() => void turnOn()} className={PRIMARY} data-testid="backup-offer-on">
            {t('e2ee.backup.turnOn')}
          </button>
        </div>
      </BackupDialog>

      <RecoveryKeyDialog
        recoveryKey={recoveryKey}
        onDone={() => {
          setRecoveryKey(null)
          void refreshBackup()
        }}
      />
    </>
  )
}

export { PRIMARY as BACKUP_PRIMARY, SECONDARY as BACKUP_SECONDARY }
