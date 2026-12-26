/**
 * What a guest tab shows (docs/federation.md 7.4, lib/guestSession): a bar saying whose
 * instance this is, the side panel when no server is open, and the page shown once the guest
 * session ended. Everything else of the app works as for anyone.
 */

import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useQueryClient } from '@tanstack/react-query'
import { Globe, House } from 'lucide-react'
import { FederationFrame, FEDERATION_BRAND, PRIMARY_BUTTON, SECONDARY_BUTTON } from './FederationFrame'
import { GUEST_ENDED_EVENT, guestSession, renewUrl } from '@/lib/guestSession'

// The bar offers to renew in the session's last hour.
const RENEW_WINDOW_MS = 60 * 60 * 1000

/** The thin bar at the top of a guest tab. */
export function GuestBar() {
  const { t, i18n } = useTranslation()
  const queryClient = useQueryClient()
  const [now, setNow] = useState(() => Date.now())
  const session = guestSession()

  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 60_000)
    // The session ended (or was revoked by the home): the app asks again who is signed in,
    // and shows the page for an ended session.
    const ended = () => void queryClient.invalidateQueries({ queryKey: ['currentUser'] })
    window.addEventListener(GUEST_ENDED_EVENT, ended)
    return () => {
      window.clearInterval(id)
      window.removeEventListener(GUEST_ENDED_EVENT, ended)
    }
  }, [queryClient])

  if (!session) return null
  const expires = new Date(session.expiresAt).getTime()
  const endsSoon = Number.isFinite(expires) && expires - now < RENEW_WINDOW_MS
  const time = Number.isFinite(expires) ? new Date(expires).toLocaleTimeString(i18n.language, { hour: '2-digit', minute: '2-digit' }) : ''

  return (
    <div
      data-testid="guest-bar"
      className="flex shrink-0 items-center gap-2 border-b border-line bg-brand/10 px-4 py-1.5 text-xs text-text-normal"
    >
      <Globe size={14} className="shrink-0 text-text-brand" aria-hidden />
      <span className="min-w-0 flex-1 truncate">
        {t('guest.bar', { host: window.location.host, domain: session.homeDomain })}
        {endsSoon && <> · {t('guest.endsAt', { time })}</>}
      </span>
      {endsSoon && (
        <a href={renewUrl(session)} className="shrink-0 font-bold text-text-brand hover:underline">
          {t('guest.renew')}
        </a>
      )}
      <a href={`${session.homeWeb}/app`} className="shrink-0 font-bold text-text-brand hover:underline">
        {t('guest.backHome', { domain: session.homeDomain })}
      </a>
    </div>
  )
}

/** The side panel of a guest tab when no server is open (where a home shows the DMs). */
export function GuestSidebar() {
  const { t } = useTranslation()
  const session = guestSession()
  if (!session) return null
  return (
    <div className="p-4 space-y-3" data-testid="guest-sidebar">
      <div className="flex items-center gap-2 text-text-primary">
        <Globe size={18} className="text-text-brand" aria-hidden />
        <p className="text-sm font-extrabold">{t('guest.sidebar.title', { host: window.location.host })}</p>
      </div>
      <p className="text-sm text-text-secondary leading-relaxed">{t('guest.sidebar.body', { domain: session.homeDomain })}</p>
      <a
        href={`${session.homeWeb}/app`}
        className="flex h-9 items-center justify-center gap-2 rounded-lg bg-brand px-4 text-sm font-bold text-white hover:bg-brand-hover"
      >
        <House size={15} aria-hidden />
        {t('guest.backHome', { domain: session.homeDomain })}
      </a>
    </div>
  )
}

/** A guest tab whose session ended: sign in again through the home, or go back there. */
export function GuestEnded() {
  const { t } = useTranslation()
  const session = guestSession()
  if (!session) return null
  return (
    <FederationFrame title={t('guest.ended.title')}>
      <p className="mb-5 text-sm text-text-secondary leading-relaxed">
        {t('guest.ended.body', { host: window.location.host, domain: session.homeDomain })}
      </p>
      <div className="flex flex-col gap-3">
        <a href={renewUrl(session)} className={PRIMARY_BUTTON} style={{ background: FEDERATION_BRAND }}>
          {t('guest.ended.again', { domain: session.homeDomain })}
        </a>
        <a href={`${session.homeWeb}/app`} className={SECONDARY_BUTTON} style={{ background: '#2B2D33' }}>
          {t('guest.backHome', { domain: session.homeDomain })}
        </a>
      </div>
    </FederationFrame>
  )
}
