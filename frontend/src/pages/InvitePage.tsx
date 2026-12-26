import { useTranslation } from 'react-i18next'
import { useEffect, useState } from 'react'
import { useParams, useNavigate } from 'react-router-dom'
import { useAuth } from '@/hooks/useAuth'
import { apiFetch, useJoinServer } from '@/hooks/useServers'
import { errorMessage, translateApiError } from '@/lib/apiErrors'
import { parsePlanLimit } from '@/lib/plans'
import { toast } from '@/stores/toastStore'
import { FederationFrame, FEDERATION_BRAND, PRIMARY_BUTTON, SECONDARY_BUTTON } from '@/components/federation/FederationFrame'

interface InvitePreview {
  serverName: string | null
  serverIcon: string | null
}

/**
 * /app/invite/:code — handles invite links.
 * Signed in: shows the server and joins only when the person says so. It used to join as the
 * page opened, so any site could send someone here and put them in a server.
 * Not signed in: redirects to the home page, where sign-in happens, and comes back here.
 */
export default function InvitePage() {
  const { t } = useTranslation()
  const { code } = useParams<{ code: string }>()
  const { isAuthenticated, isLoading } = useAuth()
  const navigate = useNavigate()
  const join = useJoinServer()
  const [preview, setPreview] = useState<InvitePreview | null>(null)

  useEffect(() => {
    if (isLoading) return

    if (!isAuthenticated) {
      navigate(`/app?redirect=/app/invite/${code}`, { replace: true })
      return
    }

    if (!code) {
      navigate('/app', { replace: true })
      return
    }

    apiFetch<InvitePreview>(`/api/invites/${encodeURIComponent(code)}`)
      .then(setPreview)
      .catch(() => navigate('/app?error=invite_failed', { replace: true }))
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isLoading, isAuthenticated, code])

  function accept() {
    if (!code) return
    join.mutateAsync(code)
      .then((server) => navigate(`/app/servers/${server.id}`, { replace: true }))
      .catch((err) => {
        // A server whose plan is full: say so, instead of landing on the home page in silence.
        if (parsePlanLimit(errorMessage(err))) toast.error(translateApiError(errorMessage(err), ''))
        navigate('/app?error=invite_failed', { replace: true })
      })
  }

  if (!preview) {
    return (
      <div className="min-h-screen flex items-center justify-center" style={{ background: 'var(--color-bg-primary)' }}>
        <p className="text-sm animate-pulse" style={{ color: 'var(--color-text-muted)' }}>
          {t('common.loading')}
        </p>
      </div>
    )
  }

  // Only a picture stored by this server: the page doesn't fetch addresses elsewhere.
  const icon = preview.serverIcon?.startsWith('/uploads/') ? preview.serverIcon : null

  return (
    <FederationFrame title={preview.serverName ?? ''}>
      {icon && <img src={icon} alt="" className="mb-4 h-16 w-16 rounded-2xl object-cover" />}
      <p className="mb-5 text-sm text-text-secondary leading-relaxed">{t('invitePage.ask')}</p>
      <div className="flex flex-col gap-3">
        <button type="button" onClick={accept} disabled={join.isPending} className={PRIMARY_BUTTON} style={{ background: FEDERATION_BRAND }}>
          {join.isPending ? t('invitePage.joining') : t('rail.joinButton')}
        </button>
        <button type="button" onClick={() => navigate('/app', { replace: true })} className={SECONDARY_BUTTON} style={{ background: '#2B2D33' }}>
          {t('common.cancel')}
        </button>
      </div>
    </FederationFrame>
  )
}
