/**
 * Configurações → Sessões: where the account is signed in. This device first,
 * then the others with when they were last used, each with "Sair"; and "Sair de todos os
 * outros". The server describes each device from the browser or app that signed in
 * (`Accounts.UserAgent`); no IP or place is shown. Signing a session out closes its
 * connection right away.
 */

import { Globe, HelpCircle, LogOut, Monitor, MonitorSmartphone, Smartphone, type LucideIcon } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import { SettingsBody, SettingsHeader, SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { EncryptionSettings } from '@/components/settings/EncryptionSettings'
import { timeAgo } from '@/lib/datetime'
import { translateApiError } from '@/lib/apiErrors'
import { toast } from '@/stores/toastStore'
import { deviceLabel, SESSIONS_COLOR, type UserSession } from '@/lib/sessions'

const ICONS: Record<UserSession['kind'], LucideIcon> = {
  desktop: Monitor,
  mobile: Smartphone,
  browser: Globe,
  unknown: HelpCircle,
}

export function SessionsSettings() {
  const { t } = useTranslation()
  const qc = useQueryClient()
  const sessions = useQuery<UserSession[]>({ queryKey: ['sessions'], queryFn: () => apiFetch('/api/me/sessions') })
  const signOut = useMutation({
    mutationFn: (id: string) => apiFetch(`/api/me/sessions/${id}`, { method: 'DELETE' }),
    onSettled: () => qc.invalidateQueries({ queryKey: ['sessions'] }),
  })
  const signOutOthers = useMutation({
    mutationFn: () => apiFetch<{ count: number }>('/api/me/sessions', { method: 'DELETE' }),
    onSettled: () => qc.invalidateQueries({ queryKey: ['sessions'] }),
  })

  const list = sessions.data ?? []
  const current = list.find((s) => s.current)
  const others = list.filter((s) => !s.current)
  const unknown = t('sessions.unknownDevice')

  async function endOne(s: UserSession) {
    try {
      await signOut.mutateAsync(s.id)
      toast.success(t('sessions.signedOut', { device: deviceLabel(s, unknown) }))
    } catch (err) {
      toast.error(t('sessions.signOutFailed'), translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence')))
    }
  }

  async function endOthers() {
    if (!window.confirm(t('sessions.signOutOthersConfirm', { count: others.length }))) return
    try {
      const { count } = await signOutOthers.mutateAsync()
      toast.success(t('sessions.signedOutOthers', { count }))
    } catch (err) {
      toast.error(t('sessions.signOutFailed'), translateApiError(err instanceof Error ? err.message : null, t('common.tryAgainSentence')))
    }
  }

  const row = (s: UserSession) => {
    const Icon = ICONS[s.kind] ?? HelpCircle
    const when = s.current
      ? t('sessions.activeNow')
      : s.lastSeenAt
        ? t('sessions.lastSeen', { time: timeAgo(s.lastSeenAt) })
        : t('sessions.signedIn', { time: timeAgo(s.createdAt) })
    return (
      <li key={s.id} className="flex items-center gap-3 px-4 py-3" data-testid="session-row">
        <span className="flex size-10 shrink-0 items-center justify-center rounded-full bg-bg-primary text-text-secondary">
          <Icon size={20} aria-hidden />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-sm font-bold text-text-primary">{deviceLabel(s, unknown)}</span>
          <span className={`block text-xs ${s.current ? 'text-text-success' : 'text-text-muted'}`}>
            {s.kind === 'desktop' || s.kind === 'mobile' ? `${t(`sessions.kind.${s.kind}`)} · ${when}` : when}
          </span>
        </span>
        {!s.current && (
          <button
            type="button"
            onClick={() => void endOne(s)}
            disabled={signOut.isPending}
            className="flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-bg-surface px-3 text-sm font-semibold text-text-primary hover:bg-bg-active cursor-pointer disabled:opacity-60"
          >
            <LogOut size={14} aria-hidden />
            {t('sessions.signOut')}
          </button>
        )}
      </li>
    )
  }

  return (
    <>
      <SettingsHeader icon={MonitorSmartphone} color={SESSIONS_COLOR} title={t('settings.tabs.sessions')} subtitle={t('sessions.subtitle')} />
      <SettingsBody>
        {sessions.isLoading && <p className="text-sm text-text-muted">{t('common.loading')}</p>}
        {sessions.isError && <p className="text-sm text-danger">{t('sessions.loadFailed')}</p>}

        {current && (
          <section className="mb-6">
            <h3 className="mb-2 text-[11px] font-extrabold uppercase tracking-[0.1em] text-text-muted">{t('sessions.thisDevice')}</h3>
            <ul className={SETTINGS_CARD}>{row(current)}</ul>
          </section>
        )}

        {sessions.isSuccess && (
          <section>
            <div className="mb-2 flex items-center justify-between gap-3">
              <h3 className="text-[11px] font-extrabold uppercase tracking-[0.1em] text-text-muted">{t('sessions.otherDevices')}</h3>
              {others.length > 0 && (
                <button
                  type="button"
                  onClick={() => void endOthers()}
                  disabled={signOutOthers.isPending}
                  className="h-8 rounded-lg border border-danger/60 px-3 text-sm font-semibold text-danger hover:bg-danger hover:text-white cursor-pointer disabled:opacity-60"
                >
                  {t('sessions.signOutOthers')}
                </button>
              )}
            </div>
            {others.length > 0 ? (
              <ul className={`divide-y divide-line ${SETTINGS_CARD}`}>{others.map(row)}</ul>
            ) : (
              <p className={`px-4 py-6 text-center text-sm text-text-muted ${SETTINGS_CARD}`}>{t('sessions.noOthers')}</p>
            )}
          </section>
        )}

        <EncryptionSettings />
      </SettingsBody>
    </>
  )
}
