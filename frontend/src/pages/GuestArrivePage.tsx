import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { FederationFrame, FEDERATION_BRAND, PRIMARY_BUTTON } from '@/components/federation/FederationFrame'
import { guestSession, safeAppPath, startGuestSession } from '@/lib/guestSession'
import { translateApiError } from '@/lib/apiErrors'

/**
 * `/app/guest#token=…[&join=code][&path=/app/…]`: where someone's home instance sends them to be
 * a guest here (docs/federation.md 7.4). The identity token is in the fragment, which browsers
 * never send to a server; it is wiped from the address bar at once, and works only once.
 *
 * It becomes a guest session kept in this tab (lib/guestSession); then the app loads again
 * (so every call carries it from the start), on the server of the invite or where the person was.
 * An invite is used at once only with `asked=1`, which home adds when the person chose to join
 * there; otherwise the invite page shows the server and asks, as any invite link does.
 */

// What the server's refusal means, as translation keys.
const REASONS: Record<string, string> = {
  not_accepting: 'guest.failed.notAccepting',
  not_allowed: 'guest.failed.notAllowed',
  suspended: 'guest.failed.suspended',
  key_changed: 'guest.failed.keyChanged',
  rate_limited: 'guest.failed.rateLimited',
}

// React runs effects twice in development; the token works once.
const used = new Set<string>()

export default function GuestArrivePage() {
  const { t } = useTranslation()
  const [params] = useState(() => new URLSearchParams(window.location.hash.slice(1)))
  const [error, setError] = useState<string | null>(null)
  const [joinError, setJoinError] = useState<string | null>(null)

  useEffect(() => {
    if (window.location.hash) window.history.replaceState(null, '', window.location.pathname)
    const token = params.get('token')
    if (!token) {
      if (guestSession()) window.location.replace('/app')
      else setError('guest.failed.other')
      return
    }
    if (used.has(token)) return
    used.add(token)

    void (async () => {
      try {
        const res = await fetch('/api/federation/guest-session', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ token }),
          credentials: 'omit',
        })
        const body = await res.json().catch(() => ({}))
        if (!res.ok) {
          setError(REASONS[body.error] ?? 'guest.failed.other')
          return
        }
        const session = {
          token: body.token as string,
          expiresAt: body.expiresAt as string,
          userId: body.user?.id as string,
          homeDomain: body.user?.homeDomain as string,
          homeWeb: body.homeWeb as string,
        }
        startGuestSession(session)
        if (!guestSession()) {
          setError('guest.failed.storage')
          return
        }

        let target = safeAppPath(params.get('path')) ?? '/app'
        const join = params.get('join')
        if (join && params.get('asked') !== '1') {
          // Not asked at home (a link someone sent, or an older home): the invite page asks.
          target = `/app/invite/${encodeURIComponent(join)}`
        } else if (join) {
          const joined = await fetch('/api/servers/join', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${session.token}` },
            body: JSON.stringify({ code: join }),
            credentials: 'omit',
          })
          const server = await joined.json().catch(() => ({}))
          // Already in it (409): the answer names it.
          const id = joined.ok ? (server?.data?.id ?? server?.id) : joined.status === 409 ? server?.serverId : null
          if (typeof id !== 'string') {
            // Signed in here, but not into that server (guests kept out, invite expired…).
            setJoinError(translateApiError(server?.error, t('rail.inviteInvalid')))
            return
          }
          target = `/app/servers/${id}`
        }
        window.location.replace(target)
      } catch {
        setError('guest.failed.other')
      }
    })()
  }, [params, t])

  return (
    <FederationFrame title={error ? t('guest.failed.title') : joinError ? t('guest.joinFailed') : t('guest.arriving')}>
      {joinError ? (
        <>
          <p className="mb-5 text-sm text-text-secondary" role="alert">
            {joinError}
          </p>
          <button type="button" onClick={() => window.location.replace('/app')} className={PRIMARY_BUTTON} style={{ background: FEDERATION_BRAND }}>
            {t('guest.continue')}
          </button>
        </>
      ) : error ? (
        <>
          <p className="mb-5 text-sm text-text-secondary" role="alert">
            {t(error)}
          </p>
          <button type="button" onClick={() => window.history.back()} className={PRIMARY_BUTTON} style={{ background: FEDERATION_BRAND }}>
            {t('common.back')}
          </button>
        </>
      ) : (
        <p className="text-sm text-text-secondary animate-pulse">{window.location.host}</p>
      )}
    </FederationFrame>
  )
}
