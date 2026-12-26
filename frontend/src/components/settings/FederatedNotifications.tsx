/**
 * "Mentions on other instances" in account settings (docs/federation.md section 10): for each
 * instance this person visits as a guest, whether being mentioned there notifies them from
 * here (their home holds the phone's push). Only the server's name travels, never the message.
 * Shown while this instance talks to others and the person has visited one.
 */

import { useTranslation } from 'react-i18next'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { apiFetch } from '@/hooks/useServers'
import { useFederationConnections, type FederationConnection } from '@/hooks/useFederation'
import { SETTINGS_CARD } from '@/components/settings/SettingsPage'
import { toast } from '@/stores/toastStore'

export function FederatedNotifications() {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const { data: connections = [] } = useFederationConnections()

  const update = useMutation({
    mutationFn: ({ domain, notify }: { domain: string; notify: boolean }) =>
      apiFetch<FederationConnection[]>(`/api/federation/connections/${encodeURIComponent(domain)}`, {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ notify }),
      }),
    onSuccess: (list) => queryClient.setQueryData(['federation', 'connections'], list),
  })

  if (connections.length === 0) return null

  async function toggle(c: FederationConnection) {
    const next = !c.notify
    const name = c.name || c.domain
    try {
      await update.mutateAsync({ domain: c.domain, notify: next })
      toast.success(t(next ? 'settings.account.federatedNotifyOn' : 'settings.account.federatedNotifyOff', { name }))
    } catch {
      toast.error(t('settings.account.federatedNotifyFailed'))
    }
  }

  return (
    <div className={`sm:col-span-2 p-4 ${SETTINGS_CARD}`} data-testid="federated-notifications">
      <p className="text-sm font-extrabold text-text-primary">{t('settings.account.federatedNotify')}</p>
      <p className="mt-0.5 text-xs text-text-muted leading-relaxed">{t('settings.account.federatedNotifyHint')}</p>
      <ul className="mt-3 divide-y divide-line">
        {connections.map((c) => (
          <li key={c.domain} className="flex items-center justify-between gap-4 py-2.5">
            <div className="min-w-0">
              <p className="truncate text-sm font-semibold text-text-primary">{c.name || c.domain}</p>
              {c.name && <p className="truncate text-xs text-text-muted">{c.domain}</p>}
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={Boolean(c.notify)}
              aria-label={t('settings.account.federatedNotifyFor', { name: c.name || c.domain })}
              disabled={update.isPending}
              onClick={() => void toggle(c)}
              className={`relative shrink-0 w-10 h-6 rounded-full transition-colors cursor-pointer disabled:opacity-60 ${c.notify ? 'bg-success' : 'bg-border'}`}
            >
              <span className={`absolute top-0.5 left-0.5 w-5 h-5 rounded-full bg-white transition-transform ${c.notify ? 'translate-x-4' : ''}`} />
            </button>
          </li>
        ))}
      </ul>
    </div>
  )
}
