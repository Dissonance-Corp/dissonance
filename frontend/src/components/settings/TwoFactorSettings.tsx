/**
 * TwoFactorSettings — Settings › My Account › two-factor sign-in.
 *
 * The card says whether it's on and how many backup codes are left. Turning it on is a
 * dialog in steps: the password again (accounts that only use Google skip it), then the QR
 * code with the key to type by hand and a first code from the app, then the ten backup
 * codes — shown this once, to copy or download. Turning it off and making new backup codes
 * ask for a current code (from the app, or a backup code).
 */

import { useEffect, useRef, useState } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { Check, Copy, Download, ShieldCheck } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { SETTINGS_CARD } from './SettingsPage'
import { translateApiError } from '@/lib/apiErrors'
import {
  backupCodesFile,
  cleanCode,
  codeComplete,
  disableTwoFactor,
  enableTwoFactor,
  fetchTwoFactor,
  groupSecret,
  newBackupCodes,
  startSetup,
  type TwoFactorSetup,
} from '@/lib/twoFactor'
import { toast } from '@/stores/toastStore'

const CARD_TITLE = 'text-sm font-extrabold text-text-primary'
const CARD_HINT = 'mt-0.5 text-xs text-text-muted leading-relaxed'
const FIELD =
  'w-full px-3 py-2.5 rounded-lg bg-bg-rail text-text-primary text-sm placeholder-text-muted outline-none border border-line focus:border-brand transition-colors'

type Flow = 'enable' | 'disable' | 'codes'
type Step = 'password' | 'scan' | 'confirm' | 'backup'

export function TwoFactorSettings({ account }: { account: string }) {
  const { t } = useTranslation()
  const status = useQuery({ queryKey: ['twoFactor'], queryFn: fetchTwoFactor })
  const [flow, setFlow] = useState<Flow | null>(null)
  const enabled = status.data?.enabled ?? false

  return (
    <div className={`sm:col-span-2 flex flex-wrap items-center justify-between gap-4 p-4 ${SETTINGS_CARD}`} data-testid="two-factor-card">
      {/* A basis for the text: on a narrow screen the keys go to their own line, rather than the
          text being squeezed to one word per line beside them. */}
      <div className="min-w-0 flex-[1_1_16rem]">
        <p className={`${CARD_TITLE} flex flex-wrap items-center gap-2`}>
          {t('settings.twoFactor.title')}
          {enabled && (
            <span className="inline-flex items-center gap-1 rounded-full bg-success/15 px-2 py-0.5 text-[11px] font-bold text-success">
              <ShieldCheck size={12} aria-hidden />
              {t('settings.twoFactor.on')}
            </span>
          )}
        </p>
        <p className={CARD_HINT}>
          {enabled
            ? t('settings.twoFactor.onHint', { count: status.data?.backupCodesLeft ?? 0 })
            : t('settings.twoFactor.offHint')}
        </p>
      </div>
      {status.isSuccess && (
        <div className="flex shrink-0 gap-2 max-sm:w-full max-sm:flex-col">
          {enabled ? (
            <>
              <button
                type="button"
                onClick={() => setFlow('codes')}
                className="h-8 rounded-lg max-sm:h-10 bg-bg-surface px-3 text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer"
              >
                {t('settings.twoFactor.newCodes')}
              </button>
              <button
                type="button"
                onClick={() => setFlow('disable')}
                className="h-8 rounded-lg max-sm:h-10 border border-danger/60 px-3 text-sm font-semibold text-danger hover:bg-danger hover:text-white cursor-pointer"
              >
                {t('settings.twoFactor.turnOff')}
              </button>
            </>
          ) : (
            <button
              type="button"
              onClick={() => setFlow('enable')}
              className="h-8 rounded-lg max-sm:h-10 bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover cursor-pointer"
            >
              {t('settings.twoFactor.turnOn')}
            </button>
          )}
        </div>
      )}
      {flow && <TwoFactorDialog flow={flow} account={account} onClose={() => setFlow(null)} />}
    </div>
  )
}

function TwoFactorDialog({ flow, account, onClose }: { flow: Flow; account: string; onClose: () => void }) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [step, setStep] = useState<Step>(flow === 'enable' ? 'password' : 'confirm')
  const [password, setPassword] = useState('')
  const [setup, setSetup] = useState<TwoFactorSetup | null>(null)
  const [code, setCode] = useState('')
  const [codes, setCodes] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [copied, setCopied] = useState<'secret' | 'codes' | null>(null)
  // Turning it on takes only the app's code; the other flows also take a backup code.
  const allowBackup = flow !== 'enable'

  // Accounts with no password (Google only) go straight to the QR code: try without one
  // first, and ask for it when the server says so. Once only (StrictMode runs effects
  // twice, and two setups would leave the screen with the older secret).
  const tried = useRef(false)
  const [checking, setChecking] = useState(flow === 'enable')
  useEffect(() => {
    if (flow !== 'enable' || tried.current) return
    tried.current = true
    startSetup()
      .then((s) => {
        setSetup(s)
        setStep('scan')
      })
      .catch(() => {})
      .finally(() => setChecking(false))
  }, [flow])

  async function run(action: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await action()
    } catch (err) {
      setError(translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence')))
    } finally {
      setBusy(false)
    }
  }

  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['twoFactor'] })
    queryClient.invalidateQueries({ queryKey: ['currentUser'] })
  }

  const submit = (e: React.FormEvent) => {
    e.preventDefault()
    if (busy) return
    if (step === 'password') {
      void run(async () => {
        setSetup(await startSetup(password))
        setStep('scan')
      })
    } else if (step === 'scan') {
      void run(async () => {
        const res = await enableTwoFactor(code)
        setCodes(res.backupCodes)
        setStep('backup')
        refresh()
        toast.success(t('settings.twoFactor.turnedOn'))
      }).finally(() => setCode(''))
    } else if (step === 'confirm' && flow === 'disable') {
      void run(async () => {
        await disableTwoFactor(code)
        refresh()
        toast.success(t('settings.twoFactor.turnedOff'))
        onClose()
      }).finally(() => setCode(''))
    } else if (step === 'confirm') {
      void run(async () => {
        const res = await newBackupCodes(code)
        setCodes(res.backupCodes)
        setStep('backup')
        refresh()
      }).finally(() => setCode(''))
    } else {
      onClose()
    }
  }

  async function copy(text: string, what: 'secret' | 'codes') {
    try {
      await navigator.clipboard.writeText(text)
      setCopied(what)
      setTimeout(() => setCopied(null), 1500)
    } catch {
      /* the codes stay on screen to copy by hand */
    }
  }

  function download() {
    const blob = new Blob([backupCodesFile(codes, account)], { type: 'text/plain' })
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = 'dissonance-backup-codes.txt'
    a.click()
    URL.revokeObjectURL(a.href)
  }

  const title =
    step === 'backup'
      ? t('settings.twoFactor.backupTitle')
      : flow === 'enable'
        ? t('settings.twoFactor.enableTitle')
        : flow === 'disable'
          ? t('settings.twoFactor.disableTitle')
          : t('settings.twoFactor.codesTitle')

  const ready =
    step === 'password'
      ? password.length > 0
      : step === 'backup'
        ? true
        : codeComplete(code, allowBackup)

  // The backup codes are shown once: closing them by accident is the one thing to avoid.
  const closable = step !== 'backup'

  return (
    <Dialog.Root open onOpenChange={(o) => !o && closable && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[70] bg-black/60" />
        <Dialog.Content
          aria-describedby={undefined}
          onEscapeKeyDown={(e) => !closable && e.preventDefault()}
          onPointerDownOutside={(e) => !closable && e.preventDefault()}
          className="fixed z-[70] left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 w-[min(92vw,26rem)] max-h-[90dvh] overflow-y-auto rounded-xl border border-border bg-bg-primary p-5 text-text-primary shadow-2xl outline-none"
          data-testid="two-factor-dialog"
        >
          <Dialog.Title className="flex items-center gap-2 text-base font-semibold">
            <ShieldCheck size={17} className="text-brand" aria-hidden />
            {title}
          </Dialog.Title>

          <form onSubmit={submit} className="mt-3 flex flex-col gap-3">
            {step === 'password' && !checking && (
              <>
                <p className="text-sm text-text-secondary">{t('settings.twoFactor.passwordHint')}</p>
                <input
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  autoComplete="current-password"
                  aria-label={t('settings.twoFactor.password')}
                  placeholder={t('settings.twoFactor.password')}
                  autoFocus
                  className={FIELD}
                />
              </>
            )}

            {step === 'scan' && setup && (
              <>
                <p className="text-sm text-text-secondary">{t('settings.twoFactor.scanHint')}</p>
                <img
                  src={setup.qr}
                  alt={t('settings.twoFactor.qrAlt')}
                  width={200}
                  height={200}
                  className="mx-auto rounded-lg bg-white p-2"
                />
                <div>
                  <p className="mb-1 text-[11px] font-bold uppercase tracking-wide text-text-muted">{t('settings.twoFactor.manualKey')}</p>
                  <div className="flex items-center gap-2 rounded-lg bg-bg-rail px-3 py-2">
                    <code className="min-w-0 flex-1 break-all font-mono text-[13px] text-text-normal" data-testid="two-factor-secret">
                      {groupSecret(setup.secret)}
                    </code>
                    <button
                      type="button"
                      onClick={() => copy(setup.secret, 'secret')}
                      title={t('common.copy')}
                      aria-label={t('common.copy')}
                      className="shrink-0 rounded p-1 text-text-secondary hover:bg-bg-active hover:text-text-primary cursor-pointer"
                    >
                      {copied === 'secret' ? <Check size={16} /> : <Copy size={16} />}
                    </button>
                  </div>
                </div>
              </>
            )}

            {step === 'confirm' && (
              <p className="text-sm text-text-secondary">
                {t(flow === 'disable' ? 'settings.twoFactor.disableHint' : 'settings.twoFactor.codesHint')}
              </p>
            )}

            {(step === 'scan' || step === 'confirm') && (
              <input
                type="text"
                value={code}
                onChange={(e) => setCode(cleanCode(e.target.value, allowBackup))}
                inputMode={allowBackup ? 'text' : 'numeric'}
                autoComplete="one-time-code"
                aria-label={t(allowBackup ? 'settings.twoFactor.codeOrBackup' : 'settings.twoFactor.code')}
                placeholder="000000"
                autoFocus={step === 'confirm'}
                spellCheck={false}
                className={`${FIELD} text-center font-mono text-xl tracking-[0.3em]`}
              />
            )}
            {(step === 'scan' || step === 'confirm') && allowBackup && (
              <p className="-mt-1 text-xs text-text-muted">{t('settings.twoFactor.backupAccepted')}</p>
            )}

            {step === 'backup' && (
              <>
                <p className="text-sm text-text-secondary">{t('settings.twoFactor.backupHint')}</p>
                <ul className="grid grid-cols-2 gap-x-4 gap-y-1.5 rounded-lg bg-bg-rail p-3 font-mono text-sm text-text-normal" data-testid="backup-codes">
                  {codes.map((c) => (
                    <li key={c} className="text-center">
                      {c}
                    </li>
                  ))}
                </ul>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => copy(codes.join('\n'), 'codes')}
                    className="flex h-8 flex-1 items-center justify-center gap-1.5 rounded-lg bg-bg-surface text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer"
                  >
                    {copied === 'codes' ? <Check size={15} /> : <Copy size={15} />}
                    {t(copied === 'codes' ? 'settings.twoFactor.copied' : 'common.copy')}
                  </button>
                  <button
                    type="button"
                    onClick={download}
                    className="flex h-8 flex-1 items-center justify-center gap-1.5 rounded-lg bg-bg-surface text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer"
                  >
                    <Download size={15} />
                    {t('settings.twoFactor.download')}
                  </button>
                </div>
              </>
            )}

            {error && (
              <p role="alert" className="text-sm text-danger">
                {error}
              </p>
            )}

            <div className="mt-2 flex justify-end gap-2">
              {closable && (
                <Dialog.Close className="h-9 rounded-md px-4 text-sm font-medium text-text-normal hover:underline cursor-pointer">
                  {t('common.cancel')}
                </Dialog.Close>
              )}
              <button
                type="submit"
                disabled={busy || checking || !ready}
                className={`h-9 rounded-md px-4 text-sm font-semibold text-white cursor-pointer disabled:opacity-50 ${
                  flow === 'disable' && step === 'confirm' ? 'bg-danger hover:bg-danger-hover' : 'bg-brand hover:bg-brand-hover'
                }`}
              >
                {step === 'password'
                  ? t('common.next')
                  : step === 'scan'
                    ? t('settings.twoFactor.turnOn')
                    : step === 'backup'
                      ? t('settings.twoFactor.saved')
                      : flow === 'disable'
                        ? t('settings.twoFactor.turnOff')
                        : t('settings.twoFactor.newCodes')}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
