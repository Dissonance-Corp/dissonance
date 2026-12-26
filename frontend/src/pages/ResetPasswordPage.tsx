import { useEffect, useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router-dom'
import { translateApiError } from '@/lib/apiErrors'
import logoVetorizada from '@/images/logo_vetorizada.png'

const BG = '#1B1C20'
const BRAND = '#7667F5'
const INPUT =
  'w-full rounded-xl border border-border bg-bg-column px-4 py-3 text-base text-text-primary outline-none placeholder:text-text-muted focus:border-brand'

type Stage = 'checking' | 'ready' | 'invalid' | 'done'
type Purpose = 'setup' | 'reset'

/**
 * Where the e-mailed link lands: `/app/reset-password#token=…`. The token is in the
 * URL fragment, which browsers never send to a server, so it stays out of access logs
 * and proxies. It is read once, kept in memory, and wiped from the address bar so
 * it does not linger in the history or get shared by accident.
 *
 * Works the same in a plain browser and inside the Electron shell: the page needs no
 * session, and afterwards the person signs in normally.
 */
export default function ResetPasswordPage() {
  const { t } = useTranslation()
  const uid = useId()
  const [token] = useState(() => new URLSearchParams(window.location.hash.slice(1)).get('token') ?? '')
  const [stage, setStage] = useState<Stage>(token ? 'checking' : 'invalid')
  const [purpose, setPurpose] = useState<Purpose>('setup')
  const [password, setPassword] = useState('')
  const [confirmation, setConfirmation] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [fieldErrors, setFieldErrors] = useState<{ password?: string; confirmation?: string }>({})

  useEffect(() => {
    if (window.location.hash) {
      window.history.replaceState(null, '', window.location.pathname + window.location.search)
    }
    if (!token) return
    let alive = true
    fetch('/auth/password/reset/check', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ token }),
    })
      .then(async (res) => {
        if (!alive) return
        if (!res.ok) return setStage('invalid')
        const data = (await res.json()) as { purpose?: Purpose }
        setPurpose(data.purpose === 'reset' ? 'reset' : 'setup')
        setStage('ready')
      })
      .catch(() => alive && setStage('invalid'))
    return () => {
      alive = false
    }
  }, [token])

  const mismatch = confirmation !== '' && password !== confirmation

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (busy || mismatch) return
    setBusy(true)
    setError(null)
    setFieldErrors({})
    try {
      const res = await fetch('/auth/password/reset', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ token, password, password_confirmation: confirmation }),
      })
      if (res.ok) return setStage('done')
      if (res.status === 410) return setStage('invalid')
      const data = (await res.json().catch(() => ({}))) as { error?: string; fields?: Record<string, string[]> }
      setError(translateApiError(data.error ?? `HTTP ${res.status}`, t('landing.loginFailed')))
      const first = (k: string) => (data.fields?.[k]?.[0] ? translateApiError(data.fields[k][0], data.fields[k][0]) : undefined)
      setFieldErrors({ password: first('password'), confirmation: first('password_confirmation') })
    } catch {
      setError(t('apiError.network'))
    } finally {
      setBusy(false)
    }
  }

  const title = stage === 'done' ? t('resetPassword.doneTitle') : stage === 'invalid' ? t('resetPassword.invalidTitle') : purpose === 'reset' ? t('resetPassword.titleReset') : t('resetPassword.titleSetup')

  const field = (key: 'password' | 'confirmation', label: string, value: string, set: (v: string) => void, hint?: string) => (
    <div>
      <label htmlFor={`${uid}-${key}`} className="mb-1.5 block text-sm font-medium text-text-secondary">
        {label}
      </label>
      <input
        id={`${uid}-${key}`}
        type="password"
        value={value}
        onChange={(e) => set(e.target.value)}
        autoComplete="new-password"
        required
        aria-invalid={fieldErrors[key] ? true : undefined}
        className={INPUT}
      />
      {fieldErrors[key] ? (
        <p className="mt-1 text-xs text-danger">{fieldErrors[key]}</p>
      ) : hint ? (
        <p className="mt-1 text-xs text-text-muted">{hint}</p>
      ) : null}
    </div>
  )

  return (
    <div data-fixed-dark className="flex min-h-[100dvh] flex-col items-center px-5 py-10 text-text-primary" style={{ backgroundColor: BG }}>
      <Link to="/app" className="mb-8 flex items-center gap-3">
        <img src={logoVetorizada} alt="" className="h-8 w-8 object-contain" />
        <span className="text-xl font-extrabold tracking-tight">Dissonance</span>
      </Link>

      <div className="w-full max-w-md rounded-2xl border p-6" style={{ background: '#202127', borderColor: '#3C3F48' }}>
        <h1 className="mb-2 text-2xl font-bold">{title}</h1>

        {stage === 'checking' && <p className="text-sm text-text-secondary">{t('resetPassword.checking')}</p>}

        {stage === 'invalid' && (
          <>
            <p className="mb-5 text-sm text-text-secondary" role="alert">
              {t('resetPassword.invalid')}
            </p>
            <Link
              to="/app?forgot=1"
              className="block rounded-xl px-7 py-3.5 text-center text-base font-semibold text-white hover:opacity-90"
              style={{ background: BRAND }}
            >
              {t('resetPassword.requestNew')}
            </Link>
          </>
        )}

        {stage === 'ready' && (
          <form onSubmit={submit} className="flex flex-col gap-4">
            <p className="text-sm text-text-secondary">
              {purpose === 'reset' ? t('resetPassword.leadReset') : t('resetPassword.leadSetup')}
            </p>
            {field('password', t('resetPassword.newPassword'), password, setPassword, t('start.passwordRule'))}
            {field('confirmation', t('resetPassword.confirmPassword'), confirmation, setConfirmation)}
            {mismatch && <p className="-mt-2 text-xs text-danger">{t('landing.form.passwordMismatch')}</p>}

            {error && (
              <div
                role="alert"
                className="rounded-lg px-4 py-3 text-sm"
                style={{ background: 'rgba(240,71,71,0.15)', color: '#F04747', border: '1px solid #F04747' }}
              >
                {error}
              </div>
            )}

            <button
              type="submit"
              disabled={busy || !password || !confirmation || mismatch}
              className="rounded-xl px-7 py-3.5 text-base font-semibold text-white hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
              style={{ background: BRAND }}
            >
              {busy ? t('resetPassword.saving') : t('resetPassword.save')}
            </button>
          </form>
        )}

        {stage === 'done' && (
          <>
            <p className="mb-5 text-sm text-text-secondary">{t('resetPassword.done')}</p>
            <div className="flex flex-col gap-3">
              <Link
                to="/app"
                className="rounded-xl px-7 py-3.5 text-center text-base font-semibold text-white hover:opacity-90"
                style={{ background: BRAND }}
              >
                {t('resetPassword.signIn')}
              </Link>
              {/* Only for someone who set the password in a browser and uses the desktop app:
                  the protocol opens the app, which then shows its own sign-in. No token goes in it. */}
              <a
                href="dissonance://open"
                className="rounded-xl px-7 py-3.5 text-center text-base font-medium hover:opacity-90"
                style={{ background: '#2B2D33' }}
              >
                {t('resetPassword.openApp')}
              </a>
            </div>
          </>
        )}
      </div>
    </div>
  )
}
