import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router-dom'
import { FederationFrame, FEDERATION_BRAND, PRIMARY_BUTTON, SECONDARY_BUTTON } from '@/components/federation/FederationFrame'
import { useFederationConnections, sameInstance } from '@/hooks/useFederation'
import { joinWasAsked } from '@/lib/guestSession'

/**
 * `/app/federation/go?to=<instance>[&join=<invite code>][&path=/app/…]`, on the person's home
 * instance (docs/federation.md 7.4): gets a one-time identity token for that instance and sends
 * the person to its own web app, where it becomes a guest session (`pages/GuestArrivePage`).
 *
 * Reached from the rail (an instance the person already visits), from an invite link of
 * another instance, and from the other instance itself when its guest session must be renewed.
 * An instance never visited before asks first, since it gets the person's name and picture.
 * A `join` is used there at once only when the person asked for it in "join a server" here
 * (`joinWasAsked`); otherwise the instance's invite page shows the server and asks.
 */

const REASONS: Record<string, string> = {
  not_allowed: 'federationGo.failed.notAllowed',
  invalid_domain: 'federationGo.failed.invalid',
  federation_off: 'federationGo.failed.off',
  guest: 'apiError.guestHere',
}

export default function FederationGoPage() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const [query] = useState(() => new URLSearchParams(window.location.search))
  const to = (query.get('to') ?? '').trim().toLowerCase()
  const join = query.get('join')
  const path = query.get('path')
  const { data: connections, isLoading } = useFederationConnections()
  const [stage, setStage] = useState<'asking' | 'going' | 'failed'>('asking')
  const [error, setError] = useState<string | null>(null)
  const started = useRef(false)

  const go = useCallback(async () => {
    if (started.current) return
    started.current = true
    setStage('going')
    try {
      const res = await fetch('/api/federation/identity-token', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ audience: to }),
        credentials: 'include',
      })
      const body = await res.json().catch(() => ({}))
      if (res.status === 422 && body.error === 'self') {
        // A link of this very instance: no guest needed.
        navigate(join ? `/app/invite/${encodeURIComponent(join)}` : '/app', { replace: true })
        return
      }
      if (!res.ok || typeof body.token !== 'string' || typeof body.web !== 'string') {
        setError(REASONS[body.error] ?? (res.status === 404 ? 'federationGo.failed.off' : 'federationGo.failed.other'))
        setStage('failed')
        started.current = false
        return
      }
      const hash = new URLSearchParams({ token: body.token })
      // Joined right away only when the person asked for it here; a link alone (any site can
      // send one) lands on that instance's invite page, which shows the server and asks.
      const asked = !!join && joinWasAsked(to, join)
      if (join && asked) {
        hash.set('join', join)
        hash.set('asked', '1')
      }
      const next = join && !asked ? `/app/invite/${encodeURIComponent(join)}` : path
      if (next) hash.set('path', next)
      window.location.replace(`${body.web}/app/guest#${hash}`)
    } catch {
      setError('federationGo.failed.other')
      setStage('failed')
      started.current = false
    }
  }, [to, join, path, navigate])

  // An instance the person already visits: straight there.
  const known = !!connections?.some((c) => sameInstance(c, to))
  useEffect(() => {
    if (to && known) void go()
  }, [to, known, go])

  if (!to) {
    return (
      <FederationFrame title={t('federationGo.failed.title')}>
        <p className="mb-5 text-sm text-text-secondary" role="alert">{t('federationGo.failed.invalid')}</p>
        <button type="button" onClick={() => navigate('/app', { replace: true })} className={PRIMARY_BUTTON} style={{ background: FEDERATION_BRAND }}>
          {t('common.back')}
        </button>
      </FederationFrame>
    )
  }

  if (stage === 'going' || isLoading || known) {
    return (
      <FederationFrame title={t('federationGo.opening', { domain: to })}>
        <p className="text-sm text-text-secondary animate-pulse">{t('federationGo.wait')}</p>
      </FederationFrame>
    )
  }

  if (stage === 'failed') {
    return (
      <FederationFrame title={t('federationGo.failed.title')}>
        <p className="mb-5 text-sm text-text-secondary" role="alert">{t(error ?? 'federationGo.failed.other', { domain: to })}</p>
        <div className="flex flex-col gap-3">
          <button type="button" onClick={() => void go()} className={PRIMARY_BUTTON} style={{ background: FEDERATION_BRAND }}>
            {t('common.tryAgain')}
          </button>
          <button type="button" onClick={() => navigate('/app', { replace: true })} className={SECONDARY_BUTTON} style={{ background: '#2B2D33' }}>
            {t('common.back')}
          </button>
        </div>
      </FederationFrame>
    )
  }

  return (
    <FederationFrame title={t('federationGo.title', { domain: to })}>
      <p className="mb-5 text-sm text-text-secondary leading-relaxed">{t('federationGo.body', { domain: to })}</p>
      <div className="flex flex-col gap-3">
        <button type="button" onClick={() => void go()} className={PRIMARY_BUTTON} style={{ background: FEDERATION_BRAND }}>
          {t('federationGo.continue')}
        </button>
        <button type="button" onClick={() => navigate('/app', { replace: true })} className={SECONDARY_BUTTON} style={{ background: '#2B2D33' }}>
          {t('common.cancel')}
        </button>
      </div>
    </FederationFrame>
  )
}
