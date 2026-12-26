import { useEffect, useId, useState } from 'react'
import { cleanCode, codeComplete } from '@/lib/twoFactor'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import { translateApiError } from '@/lib/apiErrors'
import { formatInviteCode, serverInviteCode } from '@/lib/inviteCode'
import { planLimitCode } from '@/lib/plans'
import { useResendCooldown } from '@/lib/resendCooldown'
import { CodeBoxes } from '@/components/CodeBoxes'
import { CodeStepArt } from '@/components/CodeStepArt'

/** What `/api/health` says about how people get in (see HealthController). */
export interface AuthOptions {
  google: boolean
  registration: 'invite' | 'open' | 'closed'
  /** A chat server's invite also creates an account. */
  serverInvites?: boolean
  /** No accounts yet: the first one created becomes the admin. */
  bootstrap: boolean
}

type Mode = 'login' | 'register' | 'forgot'

const BRAND = '#7667F5'

const INPUT =
  'w-full rounded-xl border border-border bg-bg-column px-4 py-3 text-base text-text-primary outline-none placeholder:text-text-muted focus:border-brand'

/** Server-side validation hints per field (`{fields: {username: ["…"]}}`), in the UI's language. */
type FieldErrors = Partial<
  Record<'username' | 'email' | 'password' | 'password_confirmation' | 'display_name' | 'invite_code', string>
>

/**
 * Username + password sign-in and sign-up for the landing page. Sign-up needs a
 * single-use invite code unless the server is open, closed, or still empty. Where the
 * server allows it, a chat server's invite does too, and the account starts in that server.
 */
export function LandingAuthForm({
  options,
  initialInvite = '',
  invited,
  initialMode,
}: {
  options: AuthOptions
  initialInvite?: string
  /** The chat server invite that brought them here: they go on to it once signed in. */
  invited?: { code: string; serverName: string | null }
  /** Opens straight on the "forgot my password" view (the reset page links here). */
  initialMode?: 'forgot'
}) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const uid = useId()
  const [mode, setMode] = useState<Mode>(initialMode ?? (initialInvite ? 'register' : 'login'))
  const [username, setUsername] = useState('')
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [confirmation, setConfirmation] = useState('')
  const [sent, setSent] = useState(false)
  // Password right, but one more step: the code e-mailed for a new device, or (two-factor
  // on) the authenticator app's code -- which also takes a backup code.
  const [codeStep, setCodeStep] = useState<'code' | 'totp' | null>(null)
  const awaitingCode = codeStep !== null
  const totp = codeStep === 'totp'
  // Two-factor only: the person has no phone and types a backup code instead of the app's.
  const [useBackup, setUseBackup] = useState(false)
  const [code, setCode] = useState('')
  const [legacyHint, setLegacyHint] = useState(false)
  const [displayName, setDisplayName] = useState('')
  const [inviteCode, setInviteCode] = useState(() => formatInviteCode(initialInvite))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [fields, setFields] = useState<FieldErrors>({})
  const { secondsLeft, restart } = useResendCooldown(email)

  const canRegister = options.registration !== 'closed' || options.bootstrap
  // The first account (empty server) types the setup code from the server log in the same field.
  const signUpInvite = (options.serverInvites && !options.bootstrap && invited?.code) || ''
  const needsInvite = (options.registration === 'invite' && !signUpInvite) || options.bootstrap
  const registering = mode === 'register' && canRegister
  const forgetting = mode === 'forgot'
  const mismatch = registering && confirmation !== '' && password !== confirmation
  const backupMode = totp && useBackup
  const stepTitle = !totp ? 'landing.form.codeTitle' : backupMode ? 'landing.form.totpBackupTitle' : 'landing.form.totpTitle'
  const stepHint = !totp ? 'landing.form.codeHint' : backupMode ? 'landing.form.totpBackupHint' : 'landing.form.totpHint'

  // A `?invite=` link that arrives after the server's answer still opens the sign-up.
  useEffect(() => {
    if (initialInvite) {
      setInviteCode(formatInviteCode(initialInvite))
      setMode('register')
    }
  }, [initialInvite])

  useEffect(() => {
    if (signUpInvite) setMode('register')
  }, [signUpInvite])

  function switchMode(next: Mode) {
    setMode(next)
    setUsername('')
    setEmail('')
    setPassword('')
    setConfirmation('')
    setDisplayName('')
    setInviteCode('')
    setError(null)
    setFields({})
    setSent(false)
    setLegacyHint(false)
    setCodeStep(null)
    setUseBackup(false)
    setCode('')
  }

  // The app's code and a backup code are typed in different fields: switching starts clean.
  function toggleBackup() {
    setUseBackup((v) => !v)
    setCode('')
    setError(null)
  }

  // The session cookie is set: the app picks the user up and leaves this page. Whoever came by
  // an invite goes on to it, or straight to the server when the sign-up already used it.
  async function signedIn(serverId?: string) {
    await queryClient.invalidateQueries({ queryKey: ['currentUser'] })
    if (serverId) navigate(`/app/servers/${serverId}`, { replace: true })
    else if (invited) navigate(`/app/invite/${invited.code}`, { replace: true })
  }

  // The pending step lives in an HttpOnly cookie; going back just forgets it here.
  function leaveCodeStep(message: string | null = null) {
    setCodeStep(null)
    setUseBackup(false)
    setCode('')
    setPassword('')
    setError(message)
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (busy) return
    setBusy(true)
    setError(null)
    setFields({})
    setLegacyHint(false)
    try {
      if (awaitingCode) {
        const res = await fetch('/auth/password/login/verify', {
          method: 'POST',
          credentials: 'include',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ code }),
        })
        if (res.ok) return await signedIn()
        const data = (await res.json().catch(() => ({}))) as { error?: string }
        const message = translateApiError(data.error ?? `HTTP ${res.status}`, t('landing.loginFailed'))
        // 410: the step is over (expired, used up, retired) -- start again from the password.
        if (res.status === 410) leaveCodeStep(message)
        else {
          setError(message)
          setCode('')
        }
        return
      }
      if (forgetting) {
        // Same answer whether or not the address has an account (the server never says).
        if (secondsLeft > 0) return
        const res = await fetch('/auth/password/forgot', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ email: email.trim() }),
        })
        // The server holds the same line (one request per address per minute): when it
        // says wait, show the time it asked for instead of a false "sent".
        if (res.status === 429) {
          const data = (await res.json().catch(() => ({}))) as {
            retryAfter?: number
          }
          restart(data.retryAfter && data.retryAfter > 0 ? data.retryAfter : undefined)
          return
        }
        restart()
        setSent(true)
        return
      }
      const body: Record<string, string> = {
        username: username.trim(),
        password,
      }
      if (registering) {
        body.email = email.trim()
        body.password_confirmation = confirmation
        if (displayName.trim()) body.display_name = displayName.trim()
        const invite = signUpInvite || serverInviteCode(inviteCode) || inviteCode.trim()
        if (invite) body.invite_code = invite
      }
      const res = await fetch(registering ? '/auth/password/register' : '/auth/password/login', {
        method: 'POST',
        credentials: 'include',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      })
      if (!registering && res.status === 202) {
        const data = (await res.json().catch(() => ({}))) as { verification?: string }
        setCodeStep(data.verification === 'totp' ? 'totp' : 'code')
        setUseBackup(false)
        setCode('')
        return
      }
      if (res.ok) {
        const { serverId } = (await res.json().catch(() => ({}))) as { serverId?: string }
        return await signedIn(serverId)
      }
      const data = (await res.json().catch(() => ({}))) as {
        error?: string
        limit?: string
        max?: number | null
        fields?: Record<string, string[]>
      }
      if (data.error === 'plan_limit') data.error = planLimitCode(data)
      const fallback = t('landing.loginFailed')
      setError(translateApiError(data.error ?? `HTTP ${res.status}`, fallback))
      // A failed sign-in with an e-mail may be an old Google account: the server has just
      // mailed it a link (and says nothing else, so this reads the same for everyone).
      if (!registering && res.status === 401 && username.includes('@')) setLegacyHint(true)
      if (data.fields) {
        const next: FieldErrors = {}
        for (const [key, messages] of Object.entries(data.fields)) {
          if (
            key in
              {
                username: 1,
                email: 1,
                password: 1,
                password_confirmation: 1,
                display_name: 1,
                invite_code: 1,
              } &&
            messages[0]
          ) {
            next[key as keyof FieldErrors] = translateApiError(messages[0], messages[0])
          }
        }
        setFields(next)
      }
    } catch {
      setError(t('apiError.network'))
    } finally {
      setBusy(false)
    }
  }

  const tab = (value: Mode, label: string) => (
    <button
      type="button"
      role="tab"
      aria-selected={mode === value}
      onClick={() => switchMode(value)}
      className={`flex-1 rounded-lg px-4 py-2 text-sm font-semibold transition-colors ${
        mode === value ? 'bg-brand text-white' : 'text-text-secondary hover:bg-white/5'
      }`}
    >
      {label}
    </button>
  )

  const field = (
    key: keyof FieldErrors,
    label: string,
    value: string,
    set: (v: string) => void,
    opts: {
      type?: string
      placeholder?: string
      autoComplete?: string
      required?: boolean
      hint?: string
      maxLength?: number
      inputMode?: 'text'
      mask?: (v: string) => string
    },
  ) => (
    <div>
      <label htmlFor={`${uid}-${key}`} className="mb-1.5 block text-sm font-medium text-text-secondary">
        {label}
      </label>
      <input
        id={`${uid}-${key}`}
        type={opts.type ?? 'text'}
        value={value}
        onChange={(e) => set(opts.mask ? opts.mask(e.target.value) : e.target.value)}
        placeholder={opts.placeholder}
        autoComplete={opts.autoComplete}
        required={opts.required}
        maxLength={opts.maxLength}
        inputMode={opts.inputMode}
        autoCapitalize={opts.mask ? 'characters' : 'none'}
        autoCorrect="off"
        spellCheck={false}
        aria-invalid={fields[key] ? true : undefined}
        className={INPUT}
      />
      {fields[key] ? (
        <p className="mt-1 text-xs text-danger">{fields[key]}</p>
      ) : opts.hint ? (
        <p className="mt-1 text-xs text-text-muted">{opts.hint}</p>
      ) : null}
    </div>
  )

  return (
    <div
      className="w-full max-w-md rounded-2xl border p-5 sm:p-6"
      style={{ background: '#202127', borderColor: '#3C3F48' }}
    >
      {invited && !forgetting && !awaitingCode && (
        <p className="mb-4 text-sm text-text-primary">
          {t(signUpInvite ? 'landing.form.invitedSignUp' : 'landing.form.invitedSignIn', {
            server: invited.serverName ?? 'Dissonance',
          })}
        </p>
      )}

      {canRegister && !forgetting && !awaitingCode && (
        <div role="tablist" className="mb-5 flex gap-1 rounded-xl bg-bg-column p-1">
          {tab('login', t('start.signIn'))}
          {tab('register', t('start.createAccount'))}
        </div>
      )}

      {mode === 'register' && !canRegister && <p className="mb-4 text-sm text-text-secondary">{t('start.closed')}</p>}
      {registering && options.bootstrap && <p className="mb-4 text-sm text-text-secondary">{t('start.firstUser')}</p>}

      {forgetting && !sent && (
        <div className="mb-5 flex flex-col items-center text-center">
          <div className="mb-3">
            <CodeStepArt kind="mail" />
          </div>
          <h2 className="mb-2 text-xl font-semibold text-text-primary">{t('landing.form.forgot')}</h2>
          <p className="text-sm text-text-secondary">{t('landing.form.forgotLead')}</p>
        </div>
      )}

      {forgetting && sent && (
        <div role="status" className="mb-5 flex flex-col items-center text-center">
          <div className="mb-3">
            <CodeStepArt kind="mail" />
          </div>
          <h2 className="mb-2 text-xl font-semibold text-text-primary">{t('landing.form.forgotSentTitle')}</h2>
          <p className="text-sm text-text-secondary">{t('landing.form.forgotSent')}</p>
        </div>
      )}

      {awaitingCode && (
        <div className="mb-5 flex flex-col items-center text-center">
          {!backupMode && (
            <div className="mb-3">
              <CodeStepArt kind={totp ? 'authenticator' : 'mail'} />
            </div>
          )}
          <h2 className="mb-2 text-xl font-semibold text-text-primary">{t(stepTitle)}</h2>
          <p className="text-sm text-text-secondary">{t(stepHint)}</p>
          {totp && !backupMode && <p className="mt-2 text-xs text-text-muted">{t('landing.form.totpApps')}</p>}
        </div>
      )}

      <form onSubmit={submit} className="flex flex-col gap-4">
        {awaitingCode ? (
          backupMode ? (
            <div>
              <label htmlFor={`${uid}-code`} className="mb-1.5 block text-sm font-medium text-text-secondary">
                {t('landing.form.totpBackupLabel')}
              </label>
              <input
                id={`${uid}-code`}
                type="text"
                value={code}
                onChange={(e) => setCode(cleanCode(e.target.value, true))}
                inputMode="text"
                autoComplete="one-time-code"
                maxLength={9}
                placeholder="xxxx-xxxx"
                required
                autoFocus
                spellCheck={false}
                aria-invalid={error ? true : undefined}
                className={`${INPUT.replace('text-base', '')} text-center font-mono text-2xl tracking-[0.25em]`}
              />
            </div>
          ) : (
            <div>
              <label htmlFor={`${uid}-code`} className="sr-only">
                {t('landing.form.codeLabel')}
              </label>
              <CodeBoxes
                id={`${uid}-code`}
                value={code}
                onChange={(raw) => setCode(cleanCode(raw, false))}
                invalid={!!error && code === ''}
              />
            </div>
          )
        ) : forgetting ? (
          field('email', t('landing.form.email'), email, setEmail, {
            type: 'email',
            autoComplete: 'email',
            required: true,
          })
        ) : (
          <>
            {field(
              'username',
              registering ? t('start.username') : t('landing.form.identifier'),
              username,
              setUsername,
              {
                autoComplete: 'username',
                required: true,
              },
            )}
            {registering &&
              field('email', t('landing.form.email'), email, setEmail, {
                type: 'email',
                autoComplete: 'email',
                required: true,
              })}
            {field('password', t('start.password'), password, setPassword, {
              type: 'password',
              autoComplete: registering ? 'new-password' : 'current-password',
              required: true,
            })}
            {registering &&
              field('password_confirmation', t('landing.form.confirmPassword'), confirmation, setConfirmation, {
                type: 'password',
                autoComplete: 'new-password',
                required: true,
              })}
            {mismatch && <p className="-mt-2 text-xs text-danger">{t('landing.form.passwordMismatch')}</p>}
          </>
        )}
        {registering &&
          field('display_name', t('start.displayName'), displayName, setDisplayName, {
            autoComplete: 'nickname',
          })}
        {registering &&
          needsInvite &&
          field('invite_code', t(options.bootstrap ? 'start.setupCode' : 'start.inviteCode'), inviteCode, setInviteCode, {
            placeholder: 'XXXX-XXXX-XXXX',
            autoComplete: 'off',
            required: true,
            inputMode: 'text',
            // A server's invite link stays as pasted; anything else is an account code (the mask
            // also cuts it to its length).
            mask: (v) => (options.serverInvites && serverInviteCode(v) ? v.trim() : formatInviteCode(v)),
            hint: options.serverInvites && !options.bootstrap ? t('start.inviteLinkHint') : undefined,
          })}

        {error && (
          <div
            role="alert"
            className="rounded-lg px-4 py-3 text-sm"
            style={{
              background: 'rgba(240,71,71,0.15)',
              color: '#F04747',
              border: '1px solid #F04747',
            }}
          >
            {error}
          </div>
        )}
        {legacyHint && (
          <div role="status" className="rounded-lg bg-bg-column px-4 py-3 text-sm text-text-secondary">
            {t('landing.form.legacyHint')}
          </div>
        )}

        <button
          type="submit"
          disabled={
            busy ||
            (awaitingCode
              ? !codeComplete(code, backupMode)
              : forgetting
                ? !email.trim() || secondsLeft > 0
                : !username.trim() ||
                  !password ||
                  (registering && (!email.trim() || !confirmation || mismatch || (needsInvite && !inviteCode.trim()))))
          }
          className="rounded-xl px-7 py-3.5 text-base font-semibold text-white hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
          style={{ background: BRAND }}
        >
          {awaitingCode
            ? busy
              ? t('landing.form.codeChecking')
              : t('landing.form.codeSubmit')
            : forgetting
              ? busy
                ? t('landing.form.forgotSending')
                : secondsLeft > 0
                  ? t('landing.form.forgotWait', { seconds: secondsLeft })
                  : t('landing.form.forgotSend')
              : busy
                ? registering
                  ? t('start.creatingAccount')
                  : t('start.signingIn')
                : registering
                  ? t('start.createAccount')
                  : t('start.signIn')}
        </button>
      </form>

      {awaitingCode && totp && (
        <button
          type="button"
          onClick={toggleBackup}
          className="mt-4 w-full text-center text-sm font-medium"
          style={{ color: '#9D93FF' }}
        >
          {t(backupMode ? 'landing.form.totpAppLink' : 'landing.form.totpBackupLink')}
        </button>
      )}
      {awaitingCode && (
        <button
          type="button"
          onClick={() => leaveCodeStep()}
          className="mt-3 w-full text-center text-sm font-medium text-text-secondary hover:text-text-primary"
        >
          {t('landing.form.codeBack')}
        </button>
      )}

      {!registering && !awaitingCode && (
        <button
          type="button"
          onClick={() => switchMode(forgetting ? 'login' : 'forgot')}
          className="mt-4 w-full text-center text-sm font-medium text-text-secondary hover:text-text-primary"
        >
          {forgetting ? t('landing.form.backToSignIn') : t('landing.form.forgot')}
        </button>
      )}
    </div>
  )
}
