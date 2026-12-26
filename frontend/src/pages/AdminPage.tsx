/**
 * AdminPage — Discord-themed administration dashboard for managing users and email allowlist.
 */

import { useTranslation } from 'react-i18next'
import { useEffect, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import {
  Shield,
  ShieldOff, ShieldAlert,
  ArrowLeft,
  Users,
  Mail,
  Plus,
  Trash2,
  Search,
  CheckCircle,
  UserCog,
  ChevronDown,
  BarChart3,
  Ticket,
  Ban,
  RotateCcw,
  Copy,
  Server as ServerIcon,
  ScrollText,
  Flag,
  Globe,
} from 'lucide-react'
import {
  useAdminUsers,
  useSetUserRole,
  useSetSuspended,
  useResetTwoFactor,
  useRevokeUserAccess,
  useAllowedEmails,
  useAddAllowedEmail,
  useRemoveAllowedEmail,
  useAccountInvites,
  useCreateAccountInvite,
  useDeleteAccountInvite,
  useAdminReports,
  type AccountInvite,
  type AdminUser,
} from '@/hooks/useAdmin'
import { assignableRoles, canActOn, isPlatformAdmin, type PlatformRole } from '@/lib/platformRoles'
import { useAuth } from '@/hooks/useAuth'
import { BiDashboard } from '@/components/admin/BiDashboard'
import { AdminServers } from '@/components/admin/AdminServers'
import { AdminLogs } from '@/components/admin/AdminLogs'
import { AdminFederation } from '@/components/admin/AdminFederation'
import { AdminSecurity } from '@/components/admin/AdminSecurity'
import { AdminReports } from '@/components/admin/AdminReports'
import { TwoFactorSettings } from '@/components/settings/TwoFactorSettings'
import { toast } from '@/stores/toastStore'
import { translateApiError, errorMessage } from '@/lib/apiErrors'
import { dateLocale } from '@/i18n'

type Tab = 'dashboard' | 'servers' | 'reports' | 'users' | 'allowlist' | 'invites' | 'federation' | 'security' | 'logs'

/**
 * The team's panel. Its powers need two-factor sign-in on (R9; the backend refuses every
 * admin call without it), so until then the page only asks for it.
 */
export default function AdminPage() {
  const { currentUser } = useAuth()
  if (!currentUser) return null
  if (!currentUser.twoFactorEnabled) return <TwoFactorRequired />
  return <AdminPanel />
}

function TwoFactorRequired() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { currentUser } = useAuth()
  const account = currentUser?.username || currentUser?.email || currentUser?.displayName || ''

  return (
    <div className="flex h-full w-full items-center justify-center overflow-y-auto bg-bg-primary p-4 text-text-primary">
      <div className="w-full max-w-lg space-y-5 rounded-xl border border-line bg-bg-surface p-6" data-testid="admin-two-factor-required">
        <div className="flex items-start gap-3">
          <div className="shrink-0 rounded-lg bg-brand p-2 text-white">
            <Shield size={22} aria-hidden />
          </div>
          <div className="min-w-0">
            <h1 className="text-lg font-bold text-text-primary">{t('admin.twoFactorRequired.title')}</h1>
            <p className="mt-1 text-sm text-text-muted">{t('admin.twoFactorRequired.body')}</p>
          </div>
        </div>
        <TwoFactorSettings account={account} />
        <button
          onClick={() => navigate('/app')}
          className="flex w-full items-center justify-center gap-2 rounded px-3 py-2 text-sm font-semibold bg-bg-primary hover:bg-bg-active text-text-normal transition-colors cursor-pointer"
        >
          <ArrowLeft size={16} />
          <span>{t('admin.backToChat')}</span>
        </button>
      </div>
    </div>
  )
}

function AdminPanel() {
  const { t } = useTranslation()
  const navigate = useNavigate()
  const { currentUser } = useAuth()
  const [activeTab, setActiveTab] = useState<Tab>('dashboard')
  const [search, setSearch] = useState('')
  const [newEmail, setNewEmail] = useState('')
  const [inviteNote, setInviteNote] = useState('')
  const [inviteEmail, setInviteEmail] = useState('')

  // Staff see the panel's read-only side: no sign-ups, no team log, no entering servers.
  const me = { id: currentUser?.id ?? '', role: currentUser?.role }
  const fullPanel = isPlatformAdmin(me.role)

  // The list comes a page at a time, filtered on the server (typing waits a moment).
  const [query, setQuery] = useState('')
  useEffect(() => {
    const id = setTimeout(() => setQuery(search), 300)
    return () => clearTimeout(id)
  }, [search])
  const usersQuery = useAdminUsers(query)
  const usersLoading = usersQuery.isLoading
  const users = usersQuery.data?.pages.flatMap((p) => p.data) ?? []
  const usersTotal = usersQuery.data?.pages[0]?.total ?? users.length
  // The row after the last one: once it scrolls into view, the next page loads.
  const moreUsersRef = useRef<HTMLTableRowElement>(null)
  const { hasNextPage, isFetchingNextPage, fetchNextPage } = usersQuery
  useEffect(() => {
    const row = moreUsersRef.current
    if (!row || !hasNextPage) return
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && !isFetchingNextPage) void fetchNextPage()
      },
      { rootMargin: '300px' }
    )
    observer.observe(row)
    return () => observer.disconnect()
  }, [hasNextPage, isFetchingNextPage, fetchNextPage, users.length, activeTab])
  const setUserRole = useSetUserRole()
  const revokeAccess = useRevokeUserAccess()
  const setSuspended = useSetSuspended()
  const resetTwoFactor = useResetTwoFactor()

  const { data: allowedEmails = [], isLoading: emailsLoading } = useAllowedEmails(fullPanel)
  const addEmail = useAddAllowedEmail()
  const removeEmail = useRemoveAllowedEmail()

  const { data: invites = [], isLoading: invitesLoading } = useAccountInvites(fullPanel)
  const { data: openReports = [] } = useAdminReports('open')
  const createInvite = useCreateAccountInvite()
  const deleteInvite = useDeleteAccountInvite()

  const filteredUsers = users

  async function handleRole(user: AdminUser, role: PlatformRole) {
    const name = user.displayName
    const roleName = t(`admin.role.${role}`)
    if (!window.confirm(t('admin.roleConfirm', { name, role: roleName }))) return
    try {
      await setUserRole.mutateAsync({ userId: user.id, role })
      toast.success(t('admin.roleChanged', { name, role: roleName }))
    } catch (err) {
      toast.error(t('admin.roleChangeFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function handleSuspend(user: AdminUser, suspended: boolean) {
    const name = user.displayName
    if (!window.confirm(t(suspended ? 'admin.suspendConfirm' : 'admin.unsuspendConfirm', { name }))) return
    try {
      await setSuspended.mutateAsync({ userId: user.id, suspended })
      toast.success(t(suspended ? 'admin.suspended' : 'admin.unsuspended', { name }))
    } catch (err) {
      toast.error(t('admin.suspendFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  // Lost phone and backup codes: the person asked for it (and must be who they say).
  async function handleResetTwoFactor(user: AdminUser) {
    const name = user.displayName
    if (!window.confirm(t('admin.resetTwoFactorConfirm', { name }))) return
    try {
      await resetTwoFactor.mutateAsync(user.id)
      toast.success(t('admin.twoFactorReset', { name }))
    } catch (err) {
      toast.error(t('admin.resetTwoFactorFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function handleRevoke(userId: string, name: string) {
    if (
      window.confirm(
        t('admin.revokeConfirm', { name })
      )
    ) {
      try {
        await revokeAccess.mutateAsync(userId)
        toast.success(t('admin.revoked', { name }))
      } catch (err) {
        toast.error(t('admin.revokeFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
      }
    }
  }

  async function handleAddEmail(e: React.FormEvent) {
    e.preventDefault()
    const email = newEmail.trim().toLowerCase()
    if (!email) return

    try {
      await addEmail.mutateAsync(email)
      toast.success(t('admin.emailAdded', { email }))
      setNewEmail('')
    } catch (err) {
      toast.error(t('admin.emailAddFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function handleRemoveEmail(email: string) {
    if (window.confirm(t('admin.emailRemoveConfirm', { email }))) {
      try {
        await removeEmail.mutateAsync(email)
        toast.success(t('admin.emailRemoved', { email }))
      } catch (err) {
        toast.error(t('admin.emailRemoveFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
      }
    }
  }

  async function handleCreateInvite(e: React.FormEvent) {
    e.preventDefault()
    try {
      const email = inviteEmail.trim()
      const invite = await createInvite.mutateAsync({ note: inviteNote.trim(), email })
      setInviteNote('')
      setInviteEmail('')
      if (!email) toast.success(t('admin.invites.created', { code: invite.code }))
      else if (invite.mail?.status === 'accepted') toast.success(t('admin.invites.emailSent', { code: invite.code, email }))
      else toast.error(t('admin.invites.emailFailed', { code: invite.code }))
    } catch (err) {
      toast.error(t('admin.invites.createFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function handleCopyInvite(code: string) {
    try {
      await navigator.clipboard.writeText(code)
      toast.success(t('admin.invites.copied'))
    } catch {
      toast.error(t('admin.invites.copyFailed'))
    }
  }

  async function handleRevokeInvite(invite: AccountInvite) {
    if (!window.confirm(t('admin.invites.revokeConfirm', { code: invite.code }))) return
    try {
      await deleteInvite.mutateAsync(invite.id)
      toast.success(t('admin.invites.revoked'))
    } catch (err) {
      toast.error(t('admin.invites.revokeFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  function inviteStatus(invite: AccountInvite): { label: string; detail: string | null; tone: 'ok' | 'used' | 'expired' } {
    const date = (iso: string) => new Date(iso).toLocaleString(dateLocale())
    if (invite.uses >= invite.maxUses) {
      const who = invite.usedBy?.displayName ?? invite.usedBy?.username ?? '—'
      return {
        label: t('admin.invites.status.used', { name: who }),
        detail: invite.usedAt ? t('admin.invites.usedAt', { date: date(invite.usedAt) }) : null,
        tone: 'used',
      }
    }
    if (invite.expiresAt && new Date(invite.expiresAt).getTime() <= Date.now()) {
      return { label: t('admin.invites.status.expired'), detail: null, tone: 'expired' }
    }
    return {
      label: t('admin.invites.status.unused'),
      detail: invite.expiresAt ? t('admin.invites.validUntil', { date: date(invite.expiresAt) }) : null,
      tone: 'ok',
    }
  }

  return (
    <div className="flex h-full w-full flex-col bg-bg-primary text-text-primary overflow-hidden select-none md:flex-row">
      {/* Navigation: top bar with scrollable tabs on small screens, sidebar from md up */}
      <div className="flex shrink-0 flex-wrap items-center border-b border-line bg-bg-surface md:w-64 md:flex-col md:flex-nowrap md:items-stretch md:border-b-0 md:border-r">
        <div className="order-1 flex min-w-0 flex-1 items-center justify-between p-3 md:flex-none md:border-b md:border-line md:p-4">
          <div className="flex min-w-0 items-center gap-2.5">
            <div className="shrink-0 rounded-lg bg-brand p-1.5 text-white">
              <Shield size={20} />
            </div>
            <div className="min-w-0">
              <h1 className="truncate text-sm font-bold text-text-primary">{t('admin.title')}</h1>
              <span className="hidden text-[11px] text-text-muted sm:block">Dissonance</span>
            </div>
          </div>
        </div>

        <nav className="order-3 flex w-full gap-1 overflow-x-auto border-t border-line p-2 md:order-2 md:w-auto md:flex-1 md:flex-col md:overflow-x-visible md:border-t-0 md:p-3">
          <button
            onClick={() => setActiveTab('dashboard')}
            className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
              activeTab === 'dashboard'
                ? 'bg-bg-active text-white font-semibold'
                : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
            }`}
          >
            <BarChart3 size={18} />
            <span>{t('admin.tab.dashboard')}</span>
          </button>

          <button
            onClick={() => setActiveTab('servers')}
            className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
              activeTab === 'servers'
                ? 'bg-bg-active text-white font-semibold'
                : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
            }`}
          >
            <ServerIcon size={18} />
            <span>{t('admin.tab.servers')}</span>
          </button>

          <button
            onClick={() => setActiveTab('reports')}
            className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
              activeTab === 'reports'
                ? 'bg-bg-active text-white font-semibold'
                : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
            }`}
          >
            <Flag size={18} />
            <span>{t('admin.tab.reports')}</span>
            {openReports.length > 0 && (
              <span className="ml-auto text-xs px-2 py-0.5 rounded-full bg-danger text-white font-semibold" data-testid="admin-open-reports">
                {openReports.length}
              </span>
            )}
          </button>

          <button
            onClick={() => setActiveTab('users')}
            className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
              activeTab === 'users'
                ? 'bg-bg-active text-white font-semibold'
                : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
            }`}
          >
            <Users size={18} />
            <span>{t('admin.tab.users')}</span>
            <span className="ml-auto text-xs px-2 py-0.5 rounded-full bg-bg-primary text-text-muted">
              {usersTotal}
            </span>
          </button>

          {fullPanel && (
            <button
              onClick={() => setActiveTab('allowlist')}
              className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
                activeTab === 'allowlist'
                  ? 'bg-bg-active text-white font-semibold'
                  : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
              }`}
            >
              <Mail size={18} />
              <span>{t('admin.tab.allowlist')}</span>
              <span className="ml-auto text-xs px-2 py-0.5 rounded-full bg-bg-primary text-text-muted">
                {allowedEmails.length}
              </span>
            </button>
          )}

          {fullPanel && (
            <button
              onClick={() => setActiveTab('invites')}
              className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
                activeTab === 'invites'
                  ? 'bg-bg-active text-white font-semibold'
                  : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
              }`}
            >
              <Ticket size={18} />
              <span>{t('admin.tab.invites')}</span>
              <span className="ml-auto text-xs px-2 py-0.5 rounded-full bg-bg-primary text-text-muted">
                {invites.length}
              </span>
            </button>
          )}

          {fullPanel && (
            <button
              onClick={() => setActiveTab('federation')}
              className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
                activeTab === 'federation'
                  ? 'bg-bg-active text-white font-semibold'
                  : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
              }`}
            >
              <Globe size={18} />
              <span>{t('admin.tab.federation')}</span>
            </button>
          )}

          {fullPanel && (
            <button
              onClick={() => setActiveTab('security')}
              className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
                activeTab === 'security'
                  ? 'bg-bg-active text-white font-semibold'
                  : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
              }`}
            >
              <ShieldAlert size={18} />
              <span>{t('admin.tab.security')}</span>
            </button>
          )}

          {fullPanel && (
            <button
              onClick={() => setActiveTab('logs')}
              className={`flex shrink-0 items-center gap-2.5 whitespace-nowrap px-3 py-2 rounded text-sm font-medium transition-colors cursor-pointer text-left md:w-full ${
                activeTab === 'logs'
                  ? 'bg-bg-active text-white font-semibold'
                  : 'text-text-muted hover:bg-bg-active hover:text-text-normal'
              }`}
            >
              <ScrollText size={18} />
              <span>{t('admin.tab.logs')}</span>
            </button>
          )}
        </nav>

        {/* Back to Chat Button */}
        <div className="order-2 shrink-0 p-3 md:order-3 md:border-t md:border-line">
          <button
            onClick={() => navigate('/app')}
            className="flex w-full items-center justify-center gap-2 whitespace-nowrap px-3 py-2 rounded text-sm font-semibold bg-bg-primary hover:bg-bg-active text-text-normal transition-colors cursor-pointer"
          >
            <ArrowLeft size={16} />
            <span>{t('admin.backToChat')}</span>
          </button>
        </div>
      </div>

      {/* Main Content Area */}
      <div className="min-h-0 min-w-0 flex-1 bg-bg-surface flex flex-col overflow-y-auto p-4 sm:p-6 md:p-8">
        <div className={`${activeTab === 'dashboard' ? 'max-w-6xl' : 'max-w-4xl'} w-full min-w-0 mx-auto space-y-6`}>
          {activeTab === 'dashboard' && <BiDashboard />}
          {activeTab === 'servers' && <AdminServers canEnter={fullPanel} />}
          {activeTab === 'reports' && <AdminReports />}
          {activeTab === 'logs' && <AdminLogs />}
          {activeTab === 'federation' && fullPanel && <AdminFederation />}
          {activeTab === 'security' && fullPanel && <AdminSecurity />}

          {activeTab === 'users' && (
            <div className="space-y-4">
              <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="min-w-0">
                  <h2 className="text-xl font-bold text-text-primary">{t('admin.users.title')}</h2>
                  <p className="text-xs text-text-muted">
                    {t('admin.users.hint')}
                  </p>
                </div>

                <div className="relative w-full sm:w-64 sm:shrink-0">
                  <Search size={15} className="absolute left-3 top-2.5 text-text-muted" />
                  <input
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder={t('admin.users.search')}
                    className="w-full pl-9 pr-3 py-1.5 rounded bg-bg-primary text-sm text-text-primary outline-none border border-bg-primary focus:border-brand"
                  />
                </div>
              </div>

              {/* Users Table */}
              <div className="bg-bg-surface rounded-lg border border-line overflow-x-auto">
                <table className="w-full min-w-[640px] text-left border-collapse text-xs">
                  <thead>
                    <tr className="border-b border-line bg-bg-secondary text-text-muted font-bold uppercase tracking-wider">
                      <th className="p-3.5">{t('admin.col.user')}</th>
                      <th className="p-3.5">{t('admin.col.email')}</th>
                      <th className="p-3.5">{t('admin.col.role')}</th>
                      <th className="p-3.5 text-right">{t('admin.col.actions')}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line">
                    {usersLoading ? (
                      <tr>
                        <td colSpan={4} className="p-8 text-center text-text-muted">
                          {t('admin.users.loading')}
                        </td>
                      </tr>
                    ) : filteredUsers.length === 0 ? (
                      <tr>
                        <td colSpan={4} className="p-8 text-center text-text-muted">
                          {t('admin.users.none')}
                        </td>
                      </tr>
                    ) : (
                      filteredUsers.map((u) => {
                        const roles = assignableRoles(me, u)
                        const canAct = canActOn(me, u)
                        const suspended = !!u.suspendedAt
                        const shownRole = u.role in ROLE_BADGE ? u.role : 'member'

                        return (
                          <tr key={u.id} className="hover:bg-bg-active transition-colors">
                            <td className="p-3.5">
                              <div className="flex items-center gap-2.5">
                                <Avatar.Root className="w-8 h-8 shrink-0 rounded-full overflow-hidden block bg-bg-primary">
                                  <PersonImage src={u.avatarUrl ?? undefined} alt={u.displayName} />
                                  <Avatar.Fallback className="w-full h-full flex items-center justify-center font-bold text-white bg-brand">
                                    {u.displayName[0]?.toUpperCase()}
                                  </Avatar.Fallback>
                                </Avatar.Root>
                                <span className="font-semibold text-text-primary">{u.displayName}</span>
                              </div>
                            </td>
                            <td className="p-3.5 break-all text-text-normal">{u.email ?? (u.username ? `@${u.username}` : '—')}</td>
                            <td className="p-3.5">
                              <span
                                className={`px-2 py-0.5 rounded text-[11px] font-bold uppercase tracking-wider ${ROLE_BADGE[shownRole]}`}
                                data-testid="admin-user-role"
                              >
                                {t(`admin.role.${shownRole}`)}
                              </span>
                              {suspended && (
                                <span
                                  className="ml-1.5 px-2 py-0.5 rounded text-[11px] font-bold uppercase tracking-wider bg-danger/15 text-danger border border-danger/40"
                                  data-testid="admin-user-suspended"
                                >
                                  {t('admin.suspendedBadge')}
                                </span>
                              )}
                              {u.twoFactor && (
                                <span
                                  className="ml-1.5 px-2 py-0.5 rounded text-[11px] font-bold uppercase tracking-wider bg-success/15 text-text-success border border-success/40"
                                  data-testid="admin-user-2fa"
                                  title={t('admin.twoFactorBadgeTip')}
                                >
                                  2FA
                                </span>
                              )}
                            </td>
                            <td className="p-3.5 text-right whitespace-nowrap space-x-2">
                              {roles.length > 0 && <RoleMenu roles={roles} onPick={(role) => void handleRole(u, role)} />}

                              {canAct && fullPanel && u.twoFactor && (
                                <button
                                  onClick={() => void handleResetTwoFactor(u)}
                                  className="px-2.5 py-1 rounded bg-bg-surface hover:bg-bg-active text-text-primary font-semibold transition-colors cursor-pointer inline-flex items-center gap-1"
                                  title={t('admin.resetTwoFactorTip')}
                                  data-testid="admin-user-reset-2fa"
                                >
                                  <ShieldOff size={13} />
                                  <span>{t('admin.resetTwoFactor')}</span>
                                </button>
                              )}

                              {canAct && !suspended && (
                                <button
                                  onClick={() => handleRevoke(u.id, u.displayName)}
                                  className="px-2.5 py-1 rounded bg-danger/15 hover:bg-danger/25 text-danger font-semibold transition-colors cursor-pointer inline-flex items-center gap-1"
                                  title={t('admin.revokeTip')}
                                >
                                  <ShieldAlert size={13} />
                                  <span>{t('admin.disconnect')}</span>
                                </button>
                              )}

                              {canAct &&
                                (suspended ? (
                                  <button
                                    onClick={() => void handleSuspend(u, false)}
                                    className="px-2.5 py-1 rounded bg-success/15 hover:bg-success/25 text-text-success font-semibold transition-colors cursor-pointer inline-flex items-center gap-1"
                                  >
                                    <RotateCcw size={13} />
                                    <span>{t('admin.unsuspend')}</span>
                                  </button>
                                ) : (
                                  <button
                                    onClick={() => void handleSuspend(u, true)}
                                    className="px-2.5 py-1 rounded bg-danger hover:bg-danger/85 text-white font-semibold transition-colors cursor-pointer inline-flex items-center gap-1"
                                    title={t('admin.suspendTip')}
                                  >
                                    <Ban size={13} />
                                    <span>{t('admin.suspend')}</span>
                                  </button>
                                ))}
                            </td>
                          </tr>
                        )
                      })
                    )}
                    {hasNextPage && (
                      <tr ref={moreUsersRef} data-testid="admin-users-more">
                        <td colSpan={4} className="p-4 text-center text-text-muted">
                          {t('admin.users.loadingMore')}
                        </td>
                      </tr>
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {activeTab === 'allowlist' && (
            <div className="space-y-4">
              <div>
                <h2 className="text-xl font-bold text-text-primary">{t('admin.tab.allowlist')}</h2>
                <p className="text-xs text-text-muted">
                  {t('admin.allowlist.hint')}
                </p>
              </div>

              {/* Add Email Form */}
              <form onSubmit={handleAddEmail} className="flex flex-col gap-2 sm:flex-row">
                <input
                  type="email"
                  value={newEmail}
                  onChange={(e) => setNewEmail(e.target.value)}
                  placeholder={t('admin.allowlist.placeholder')}
                  className="min-w-0 flex-1 px-3.5 py-2 rounded bg-bg-primary text-sm text-text-primary outline-none border border-bg-primary focus:border-brand"
                />
                <button
                  type="submit"
                  disabled={!newEmail.trim()}
                  className="flex items-center justify-center gap-1.5 whitespace-nowrap px-4 py-2 rounded text-sm font-semibold bg-success hover:bg-success-hover text-white transition-colors cursor-pointer disabled:opacity-50"
                >
                  <Plus size={16} />
                  <span>{t('admin.allowlist.add')}</span>
                </button>
              </form>

              {/* Allowed Emails List */}
              <div className="bg-bg-surface rounded-lg border border-line overflow-hidden">
                <table className="w-full text-left border-collapse text-xs">
                  <thead>
                    <tr className="border-b border-line bg-bg-secondary text-text-muted font-bold uppercase tracking-wider">
                      <th className="p-3.5">{t('admin.col.allowedEmail')}</th>
                      <th className="p-3.5 text-right">{t('admin.col.action')}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line">
                    {emailsLoading ? (
                      <tr>
                        <td colSpan={2} className="p-8 text-center text-text-muted">
                          {t('admin.allowlist.loading')}
                        </td>
                      </tr>
                    ) : allowedEmails.length === 0 ? (
                      <tr>
                        <td colSpan={2} className="p-8 text-center text-text-muted">
                          {t('admin.allowlist.none')}
                        </td>
                      </tr>
                    ) : (
                      allowedEmails.map((email) => (
                        <tr key={email} className="hover:bg-bg-active transition-colors">
                          <td className="p-3.5 font-medium text-text-primary">
                            <div className="flex items-center gap-2">
                              <CheckCircle size={15} className="shrink-0 text-text-success" />
                              <span className="min-w-0 break-all">{email}</span>
                            </div>
                          </td>
                          <td className="p-3.5 text-right">
                            <button
                              onClick={() => handleRemoveEmail(email)}
                              className="p-1.5 rounded text-text-muted hover:text-danger hover:bg-bg-primary transition-colors cursor-pointer"
                              title={t('admin.allowlist.remove')}
                            >
                              <Trash2 size={15} />
                            </button>
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {activeTab === 'invites' && (
            <div className="space-y-4">
              <div>
                <h2 className="text-xl font-bold text-text-primary">{t('admin.invites.title')}</h2>
                <p className="text-xs text-text-muted">{t('admin.invites.hint')}</p>
              </div>

              <form onSubmit={handleCreateInvite} className="flex flex-col gap-2 sm:flex-row">
                <input
                  value={inviteNote}
                  onChange={(e) => setInviteNote(e.target.value)}
                  maxLength={200}
                  placeholder={t('admin.invites.notePlaceholder')}
                  className="min-w-0 flex-1 px-3.5 py-2 rounded bg-bg-primary text-sm text-text-primary outline-none border border-bg-primary focus:border-brand"
                />
                <input
                  type="email"
                  value={inviteEmail}
                  onChange={(e) => setInviteEmail(e.target.value)}
                  maxLength={160}
                  placeholder={t('admin.invites.emailPlaceholder')}
                  aria-label={t('admin.invites.emailPlaceholder')}
                  className="min-w-0 flex-1 px-3.5 py-2 rounded bg-bg-primary text-sm text-text-primary outline-none border border-bg-primary focus:border-brand"
                />
                <button
                  type="submit"
                  disabled={createInvite.isPending}
                  className="flex items-center justify-center gap-1.5 whitespace-nowrap px-4 py-2 rounded text-sm font-semibold bg-success hover:bg-success-hover text-white transition-colors cursor-pointer disabled:opacity-50"
                >
                  <Plus size={16} />
                  <span>{t('admin.invites.create')}</span>
                </button>
              </form>

              <div className="bg-bg-surface rounded-lg border border-line overflow-x-auto">
                <table className="w-full min-w-[520px] text-left border-collapse text-xs">
                  <thead>
                    <tr className="border-b border-line bg-bg-secondary text-text-muted font-bold uppercase tracking-wider">
                      <th className="p-3.5">{t('admin.invites.col.code')}</th>
                      <th className="p-3.5">{t('admin.invites.col.status')}</th>
                      <th className="p-3.5 text-right">{t('admin.col.action')}</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line">
                    {invitesLoading ? (
                      <tr>
                        <td colSpan={3} className="p-8 text-center text-text-muted">
                          {t('admin.invites.loading')}
                        </td>
                      </tr>
                    ) : invites.length === 0 ? (
                      <tr>
                        <td colSpan={3} className="p-8 text-center text-text-muted">
                          {t('admin.invites.none')}
                        </td>
                      </tr>
                    ) : (
                      invites.map((invite) => {
                        const status = inviteStatus(invite)
                        const usable = status.tone === 'ok'
                        return (
                          <tr key={invite.id} className="hover:bg-bg-active transition-colors">
                            <td className="p-3.5">
                              <code
                                className={`font-mono text-sm font-semibold tracking-wider ${
                                  usable ? 'text-text-primary' : 'text-text-muted line-through'
                                }`}
                              >
                                {invite.code}
                              </code>
                              {invite.note && <p className="mt-0.5 break-words text-text-muted">{invite.note}</p>}
                              {invite.createdBy && (
                                <p className="mt-0.5 text-text-muted">
                                  {t('admin.invites.createdBy', { name: invite.createdBy.displayName })}
                                </p>
                              )}
                            </td>
                            <td className="p-3.5">
                              <span
                                className={`px-2 py-0.5 rounded text-[11px] font-bold ${
                                  status.tone === 'ok'
                                    ? 'bg-success/15 text-text-success'
                                    : status.tone === 'used'
                                      ? 'bg-brand/20 text-brand'
                                      : 'bg-bg-primary text-text-muted'
                                }`}
                              >
                                {status.label}
                              </span>
                              {status.detail && <p className="mt-1 text-text-muted">{status.detail}</p>}
                            </td>
                            <td className="p-3.5 text-right whitespace-nowrap">
                              {usable && (
                                <button
                                  onClick={() => handleCopyInvite(invite.code)}
                                  className="p-1.5 rounded text-text-muted hover:text-text-primary hover:bg-bg-primary transition-colors cursor-pointer"
                                  title={t('admin.invites.copy')}
                                  aria-label={t('admin.invites.copy')}
                                >
                                  <Copy size={15} />
                                </button>
                              )}
                              <button
                                onClick={() => handleRevokeInvite(invite)}
                                className="p-1.5 rounded text-text-muted hover:text-danger hover:bg-bg-primary transition-colors cursor-pointer"
                                title={t('admin.invites.revoke')}
                                aria-label={t('admin.invites.revoke')}
                              >
                                <Trash2 size={15} />
                              </button>
                            </td>
                          </tr>
                        )
                      })
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

/** Badge colors per platform role, top to bottom. */
const ROLE_BADGE: Record<string, string> = {
  owner: 'bg-brand text-white border border-brand',
  admin: 'bg-brand/20 text-brand border border-brand/40',
  staff: 'bg-success/15 text-text-success border border-success/40',
  member: 'bg-bg-primary text-text-muted',
}

/** "Papel": the roles I may give this account (lib/platformRoles). */
function RoleMenu({ roles, onPick }: { roles: PlatformRole[]; onPick: (role: PlatformRole) => void }) {
  const { t } = useTranslation()
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger asChild>
        <button
          title={t('admin.roleMenuTip')}
          className="group px-2.5 py-1 rounded bg-brand hover:bg-brand-hover text-white font-semibold transition-colors cursor-pointer inline-flex items-center gap-1"
        >
          <UserCog size={13} />
          <span>{t('admin.roleMenu')}</span>
          <ChevronDown size={12} className="transition-transform group-data-[state=open]:rotate-180" />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          sideOffset={4}
          className="min-w-48 rounded-xl p-1.5 shadow-2xl z-50 text-xs font-semibold bg-bg-surface border border-border"
        >
          {roles.map((role) => (
            <DropdownMenu.Item
              key={role}
              onSelect={() => onPick(role)}
              className="flex items-center px-2.5 py-2 rounded cursor-pointer outline-none transition-colors text-text-normal data-[highlighted]:bg-brand data-[highlighted]:text-white"
            >
              {t(`admin.setRole.${role}`)}
            </DropdownMenu.Item>
          ))}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  )
}
