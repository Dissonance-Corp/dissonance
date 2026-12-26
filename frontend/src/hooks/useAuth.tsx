import { createContext, useContext, useEffect, ReactNode } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { updateGlobalStatus, updateGlobalProfile, onStatusPreference } from '@/stores/presenceStore'
import { stopPush } from '@/lib/pushNotifications'
import { signOutE2ee } from '@/e2ee/session'
import { clearVoiceSession } from '@/lib/voiceSession'
import type { PlatformRole } from '@/lib/platformRoles'
import { endGuestSession, guestSession } from '@/lib/guestSession'

export interface CurrentUser {
  id: string
  /** Accounts created with a username and password have no email. */
  email: string | null
  username?: string | null
  displayName: string
  avatarUrl: string | null
  status: 'online' | 'away' | 'dnd' | 'invisible' | 'offline'
  role: PlatformRole
  allowNudges?: boolean
  bio?: string | null
  bannerColor?: string | null
  showGameActivity?: boolean
  /** WoW Forever's status in the rail (opt-in, Settings > Games). */
  showWowStatus?: boolean
  /** Friend requests from other instances (docs/federation.md section 8). */
  federatedRequests?: boolean
  /** Status shown to friends on other instances (docs/federation.md section 10). */
  federatedPresence?: boolean
  /** Whether this instance talks to others (the federation settings show only then). */
  federation?: boolean
  /** The team's powers need it on (R9): without it a team account works as a member. */
  twoFactorEnabled?: boolean
}

interface AuthContextValue {
  currentUser: CurrentUser | null
  isLoading: boolean
  isAuthenticated: boolean
  logout: () => Promise<void>
  updateStatus: (status: CurrentUser['status']) => Promise<void>
  updateUser: (fields: Partial<CurrentUser>) => Promise<void>
}

const AuthContext = createContext<AuthContextValue | null>(null)

async function fetchCurrentUser(): Promise<CurrentUser> {
  const res = await fetch('/api/me', { credentials: 'include' })
  if (res.status === 401) throw new Error('unauthenticated')
  if (!res.ok) throw new Error('failed to fetch user')
  const body = await res.json()
  return body.data as CurrentUser
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient()

  const { data: currentUser, isLoading } = useQuery<CurrentUser | null>({
    queryKey: ['currentUser'],
    queryFn: async () => {
      try {
        return await fetchCurrentUser()
      } catch {
        return null
      }
    },
    staleTime: 1000 * 60 * 5, // 5 minutes
    retry: false,
  })

  async function logout() {
    // Signing out ends the call for good: it must not come back with the next sign-in.
    clearVoiceSession()
    // A guest tab (lib/guestSession): leaving ends the guest session here and goes back home.
    const guest = guestSession()
    if (guest) {
      await fetch('/auth/logout', { method: 'DELETE' }).catch(() => undefined)
      endGuestSession()
      queryClient.clear()
      window.location.href = `${guest.homeWeb}/app`
      return
    }
    // Antes de sair: a rota do token precisa da sessão ainda válida.
    await stopPush()
    // While the session is still valid: this browser leaves its encrypted conversations
    // and erases what it kept of them.
    await signOutE2ee()
    await fetch('/auth/logout', { method: 'DELETE', credentials: 'include' })
    queryClient.clear()
    window.location.href = '/app'
  }

  // The stored status preference is the server's: it tells us when we (re)connect and when
  // another session of ours changes it, so every open window shows the same choice.
  useEffect(() => {
    onStatusPreference((status) => {
      queryClient.setQueryData<CurrentUser | null>(['currentUser'], (prev) =>
        prev && prev.status !== status ? { ...prev, status } : prev
      )
    })
    return () => onStatusPreference(null)
  }, [queryClient])

  /**
   * Saves a manual status choice. Over the open connection when there is one (the server
   * stores it and publishes it to everyone, including our other sessions); over HTTP
   * otherwise. Being idle never comes through here: it is not a choice.
   */
  function applyStatus(status: CurrentUser['status']): boolean {
    if (status === 'offline') status = 'invisible'
    queryClient.setQueryData<CurrentUser | null>(['currentUser'], (prev) =>
      prev ? { ...prev, status } : prev
    )
    // true when it still has to be saved over HTTP (no open connection)
    return !updateGlobalStatus(status)
  }

  async function updateStatus(choice: CurrentUser['status']) {
    // The same value the screen shows ("offline" is invisible), not the raw choice.
    const status = choice === 'offline' ? 'invisible' : choice
    if (!applyStatus(status)) return
    try {
      await fetch('/api/me', {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ status }),
        credentials: 'include',
      })
    } catch (err) {
      console.error('Failed to persist status to backend:', err)
    }
  }

  async function updateUser(fields: Partial<CurrentUser>) {
    queryClient.setQueryData<CurrentUser | null>(['currentUser'], (prev) =>
      prev ? { ...prev, ...fields } : prev
    )

    // A status change goes over the open connection when there is one; if so it is not repeated in the PATCH.
    const statusViaHttp = fields.status ? applyStatus(fields.status) : false

    if ((fields.displayName !== undefined || fields.avatarUrl !== undefined) && currentUser?.id) {
      updateGlobalProfile(fields.displayName ?? currentUser.displayName, fields.avatarUrl !== undefined ? fields.avatarUrl : currentUser.avatarUrl)
    }

    try {
      await fetch('/api/me', {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          displayName: fields.displayName,
          avatarUrl: fields.avatarUrl,
          status: statusViaHttp ? (fields.status === 'offline' ? 'invisible' : fields.status) : undefined,
          allowNudges: fields.allowNudges,
          bio: fields.bio,
          bannerColor: fields.bannerColor,
          showGameActivity: fields.showGameActivity,
          showWowStatus: fields.showWowStatus,
          federatedRequests: fields.federatedRequests,
          federatedPresence: fields.federatedPresence,
        }),
        credentials: 'include',
      })
      queryClient.invalidateQueries({ queryKey: ['server'] })
      queryClient.invalidateQueries({ queryKey: ['profile'] })
    } catch (err) {
      console.error('Failed to update user profile:', err)
    }
  }

  return (
    <AuthContext.Provider
      value={{
        currentUser: currentUser ?? null,
        isLoading,
        isAuthenticated: !!currentUser,
        logout,
        updateStatus,
        updateUser,
      }}
    >
      {children}
    </AuthContext.Provider>
  )
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext)
  if (!ctx) throw new Error('useAuth must be used within AuthProvider')
  return ctx
}
