import { useEffect } from 'react'
import { Navigate, useLocation } from 'react-router-dom'
import { useAuth } from '@/hooks/useAuth'
import { useComposerStore } from '@/stores/composerStore'
import { isTeam } from '@/lib/platformRoles'
import { isGuestTab } from '@/lib/guestSession'
import { GuestEnded } from '@/components/federation/GuestParts'

/** The app's home: the landing page for guests, the app itself once signed in. */
const HOME = '/app'

interface Props {
  children: React.ReactNode
  requireAdmin?: boolean
  /** Shown instead of the children to signed-out visitors at the home path. */
  guest?: React.ReactNode
  /** Show `guest` at this route's own path too (sign in, then the page goes on). */
  guestHere?: boolean
}

/**
 * Wraps any route that requires authentication.
 * While auth state is loading, shows nothing (prevents flash).
 * If the user is not authenticated, shows `guest` at /app (the landing page, where
 * sign-in happens) and redirects every other protected path there.
 * If requireAdmin is true and the user isn't on the Dissonance team (lib/platformRoles), redirects to /app.
 */
export default function ProtectedRoute({ children, requireAdmin, guest, guestHere }: Props) {
  const { currentUser, isAuthenticated, isLoading } = useAuth()
  const { pathname } = useLocation()
  // Unsent drafts are kept per account (stores/composerStore).
  const userId = currentUser?.id ?? null
  useEffect(() => {
    if (!isLoading) useComposerStore.getState().setOwner(userId)
  }, [userId, isLoading])

  if (isLoading) {
    return (
      <div className="flex h-full items-center justify-center bg-[var(--color-bg-primary)]">
        <span className="text-[var(--color-text-muted)] text-sm animate-pulse">Carregando…</span>
      </div>
    )
  }

  if (!isAuthenticated) {
    // A guest tab of another instance's person whose session ended (lib/guestSession).
    if (isGuestTab()) return <GuestEnded />
    if (guest && (guestHere || pathname.replace(/\/+$/, '') === HOME)) return <>{guest}</>
    return <Navigate to={HOME} replace />
  }

  if (requireAdmin && !isTeam(currentUser?.role)) {
    return <Navigate to={HOME} replace />
  }

  return <>{children}</>
}
