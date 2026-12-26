import { useTranslation } from 'react-i18next'
import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Link, Navigate, useSearchParams } from 'react-router-dom'
import { Mic, Lock, MonitorPlay } from 'lucide-react'
import { useAuth } from '@/hooks/useAuth'
import { apiFetch } from '@/hooks/useServers'
import { serverInviteCode } from '@/lib/inviteCode'
import logoVetorizada from '@/images/logo_vetorizada.png'
import { isNativeApp, startMobileLogin } from '@/lib/mobileLogin'
import { LandingAuthForm, type AuthOptions } from '@/components/LandingAuthForm'

// Same dark tones used inside the logged-in app (see index.css). Hard-coded on
// purpose: the landing page is always dark, whatever theme the user picked.
const BG = '#1B1C20'
const BRAND = '#7667F5'

const BACKGROUND = [
  'radial-gradient(1.5px 1.5px at 8% 12%, rgba(255,255,255,.35), transparent)',
  'radial-gradient(1px 1px at 22% 70%, rgba(255,255,255,.3), transparent)',
  'radial-gradient(2px 2px at 35% 28%, rgba(255,255,255,.25), transparent)',
  'radial-gradient(1px 1px at 48% 85%, rgba(255,255,255,.3), transparent)',
  'radial-gradient(1.5px 1.5px at 63% 15%, rgba(255,255,255,.3), transparent)',
  'radial-gradient(1px 1px at 77% 62%, rgba(255,255,255,.25), transparent)',
  'radial-gradient(2px 2px at 90% 35%, rgba(255,255,255,.3), transparent)',
  'radial-gradient(1px 1px at 95% 88%, rgba(255,255,255,.3), transparent)',
  'radial-gradient(ellipse at 72% 38%, rgba(118,103,245,.22) 0%, rgba(118,103,245,0) 55%)',
].join(', ')

/** `?error=` codes the sign-in can come back with, as catalog keys. */
const ERROR_MESSAGES: Record<string, string> = {
  unauthorized: 'landing.unauthorized',
  suspended: 'apiError.accountSuspended',
}

/** Used until (or unless) the server's /api/health answers: password sign-in only. */
const DEFAULT_OPTIONS: AuthOptions = { google: false, registration: 'invite', bootstrap: false }

async function fetchAuthOptions(): Promise<AuthOptions> {
  const res = await fetch('/api/health')
  if (!res.ok) throw new Error('health')
  const body = (await res.json()) as { auth?: Partial<AuthOptions> }
  return { ...DEFAULT_OPTIONS, ...body.auth }
}

/**
 * Public home page — shown at "/" to visitors who are not signed in.
 * Sign-in starts here (username + password, sign-up with a single-use invite
 * code; Google SSO only when the server switches it on). There is no separate
 * login page. Authenticated users are sent straight to the app.
 */
export default function LandingPage() {
  const { t } = useTranslation()
  const { isAuthenticated, isLoading } = useAuth()
  const [searchParams] = useSearchParams()
  const [mobileFailed, setMobileFailed] = useState(false)
  const { data: options = DEFAULT_OPTIONS } = useQuery({
    queryKey: ['authOptions'],
    queryFn: fetchAuthOptions,
    staleTime: 60_000,
    retry: false,
  })
  // Sent here by a chat server's invite link (InvitePage): nothing is said of one that is gone.
  const inviteCode = serverInviteCode(searchParams.get('redirect') ?? '')
  const { data: invite } = useQuery({
    queryKey: ['invitePreview', inviteCode],
    queryFn: () => apiFetch<{ serverName: string | null }>(`/api/invites/${inviteCode}`),
    enabled: inviteCode !== '',
    retry: false,
  })
  const errorParam = searchParams.get('error') ?? (mobileFailed ? 'mobile_login' : null)

  // In the Android/iOS app Google refuses the embedded WebView: sign in through
  // the system browser and come back with a one-time code (see lib/mobileLogin).
  const handleGoogleClick = (e: React.MouseEvent) => {
    if (!isNativeApp()) return
    e.preventDefault()
    setMobileFailed(false)
    void startMobileLogin().then((result) => {
      if (result.ok) window.location.reload()
      else if (result.reason !== 'cancelled') setMobileFailed(true)
    })
  }

  if (isLoading) return null
  if (isAuthenticated) return <Navigate to="/app" replace />

  const features = [
    { icon: <Mic size={18} />, title: t('landing.f.voice.title'), text: t('landing.f.voice.text') },
    { icon: <MonitorPlay size={18} />, title: t('landing.f.live.title'), text: t('landing.f.live.text') },
    { icon: <Lock size={18} />, title: t('landing.f.invite.title'), text: t('landing.f.invite.text') },
  ]

  // One screen, no scrolling to sign in: on a phone the brand, a short pitch, the features as
  // small chips and the form; on a computer the pitch (with the features) beside the form.
  // Short phones (the app's WebView loses the system bars) drop the lead, then the chips.
  return (
    <div
      data-fixed-dark
      className="flex min-h-[100dvh] flex-col overflow-x-hidden text-text-primary"
      style={{ background: BACKGROUND, backgroundColor: BG }}
    >
      <header className="flex shrink-0 items-center px-5 pb-2 pt-[max(1rem,env(safe-area-inset-top))] sm:px-6 lg:px-8 lg:pt-6">
        {/* Only the logo: the name is the big title right below. */}
        <Link to="/app" className="flex items-center">
          <img src={logoVetorizada} alt="Dissonance" className="h-9 w-9 object-contain" />
        </Link>
      </header>

      <main className="flex flex-1 items-center">
        <div className="mx-auto grid w-full max-w-6xl items-center gap-6 px-5 py-4 max-lg:[@media(max-height:720px)]:gap-4 max-lg:[@media(max-height:720px)]:py-2 sm:px-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,28rem)] lg:gap-16 lg:px-8 lg:py-8">
          <section>
            <h1 className="text-[1.85rem] font-black uppercase leading-[1.02] tracking-tight sm:text-5xl lg:text-6xl lg:leading-[0.98]">
              {t('landing.headline')}
            </h1>
            <p className="mt-3 max-w-xl text-[15px] leading-relaxed text-text-secondary sm:mt-5 sm:text-lg max-lg:[@media(max-height:720px)]:hidden">
              {t('landing.lead')}
            </p>

            {/* Phone: the features in one line of chips */}
            <ul className="mt-4 flex flex-wrap gap-1.5 lg:hidden max-lg:[@media(max-height:720px)]:mt-3 max-lg:[@media(max-height:660px)]:hidden" aria-label={t('landing.featuresLabel')}>
              {features.map((f) => (
                <li
                  key={f.title}
                  className="flex h-7 items-center gap-1 rounded-full border border-white/10 bg-white/5 px-2 text-[11px] font-bold whitespace-nowrap text-text-normal"
                >
                  <span className="text-text-brand [&_svg]:size-3">{f.icon}</span>
                  {f.title}
                </li>
              ))}
            </ul>

            {/* Computer: the same features, with a line each */}
            <ul className="mt-10 hidden max-w-xl flex-col gap-5 lg:flex" aria-label={t('landing.featuresLabel')}>
              {features.map((f) => (
                <li key={f.title} className="flex items-start gap-4">
                  <span
                    className="flex size-10 shrink-0 items-center justify-center rounded-xl text-white"
                    style={{ background: BRAND }}
                  >
                    {f.icon}
                  </span>
                  <span>
                    <span className="block font-bold">{f.title}</span>
                    <span className="mt-0.5 block text-sm leading-relaxed text-text-secondary">{f.text}</span>
                  </span>
                </li>
              ))}
            </ul>
          </section>

          <section className="flex w-full flex-col gap-3 lg:justify-self-end">
            {errorParam && (
              <div
                className="max-w-md rounded-lg px-4 py-3 text-sm"
                style={{
                  background: 'rgba(240,71,71,0.15)',
                  color: '#F04747',
                  border: '1px solid #F04747',
                }}
                role="alert"
              >
                {t(ERROR_MESSAGES[errorParam] ?? 'landing.loginFailed')}
              </div>
            )}

            <LandingAuthForm
              options={options}
              initialInvite={searchParams.get('invite') ?? ''}
              invited={invite && { code: inviteCode, serverName: invite.serverName }}
              initialMode={searchParams.get('forgot') ? 'forgot' : undefined}
            />
            {options.google && (
              <a
                href="/auth/google"
                onClick={handleGoogleClick}
                aria-label={t('landing.google')}
                className="flex max-w-md items-center justify-center gap-3 rounded-2xl bg-white px-7 py-3.5 text-base font-medium text-[#3c4043] hover:opacity-90"
              >
                <GoogleIcon />
                {t('landing.google')}
              </a>
            )}

            <p className="max-w-md text-center text-xs text-text-muted">{t('landing.inviteOnly')}</p>
          </section>
        </div>
      </main>

      <footer className="hidden shrink-0 py-5 text-center text-xs text-text-muted lg:block">{t('landing.footer')}</footer>
    </div>
  )
}

function GoogleIcon() {
  return (
    <svg width="20" height="20" viewBox="0 0 18 18" aria-hidden="true">
      <path
        fill="#4285F4"
        d="M17.64 9.2c0-.637-.057-1.251-.164-1.84H9v3.481h4.844a4.14 4.14 0 0 1-1.796 2.716v2.259h2.908c1.702-1.567 2.684-3.875 2.684-6.615Z"
      />
      <path
        fill="#34A853"
        d="M9 18c2.43 0 4.467-.806 5.956-2.18l-2.908-2.259c-.806.54-1.837.86-3.048.86-2.344 0-4.328-1.584-5.036-3.711H.957v2.332A8.997 8.997 0 0 0 9 18Z"
      />
      <path
        fill="#FBBC05"
        d="M3.964 10.71A5.41 5.41 0 0 1 3.682 9c0-.593.102-1.17.282-1.71V4.958H.957A8.996 8.996 0 0 0 0 9c0 1.452.348 2.827.957 4.042l3.007-2.332Z"
      />
      <path
        fill="#EA4335"
        d="M9 3.58c1.321 0 2.508.454 3.44 1.345l2.582-2.58C13.463.891 11.426 0 9 0A8.997 8.997 0 0 0 .957 4.958L3.964 7.29C4.672 5.163 6.656 3.58 9 3.58Z"
      />
    </svg>
  )
}
