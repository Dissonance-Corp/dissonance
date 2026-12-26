/**
 * Admin "Registro" tab: what the admins did, newest first (entering servers hidden, what
 * the team changed inside servers, promoting, revoking, invites, the allowlist), with who
 * did it, when and from where.
 */

import { useTranslation } from 'react-i18next'
import { Loader2 } from 'lucide-react'
import { useAdminLogs } from '@/hooks/useAdmin'
import { dateLocale } from '@/i18n'
import { logActionKey, logRoleChange, logSubject } from '@/lib/adminLogActions'

export function AdminLogs() {
  const { t } = useTranslation()
  const { data: logs = [], isLoading } = useAdminLogs()

  return (
    <div className="space-y-4">
      <div className="min-w-0">
        <h2 className="text-xl font-bold text-text-primary">{t('admin.logs.title')}</h2>
        <p className="text-xs text-text-muted">{t('admin.logs.hint')}</p>
      </div>

      {isLoading ? (
        <div className="flex justify-center py-10">
          <Loader2 size={20} className="animate-spin text-text-muted" />
        </div>
      ) : logs.length === 0 ? (
        <p className="py-10 text-center text-sm text-text-muted">{t('admin.logs.none')}</p>
      ) : (
        <div className="bg-bg-surface rounded-lg border border-line overflow-x-auto">
          <table className="w-full min-w-[620px] text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-line bg-bg-secondary text-text-muted font-bold uppercase tracking-wider">
                <th className="p-3.5">{t('admin.logs.col.when')}</th>
                <th className="p-3.5">{t('admin.logs.col.who')}</th>
                <th className="p-3.5">{t('admin.logs.col.what')}</th>
                <th className="p-3.5">{t('admin.logs.col.ip')}</th>
              </tr>
            </thead>
            <tbody>
              {logs.map((entry) => {
                const key = logActionKey(entry.action)
                const change = logRoleChange(entry.metadata)
                const about = [
                  logSubject(entry.metadata),
                  change && `${t(`admin.role.${change.from}`)} → ${t(`admin.role.${change.to}`)}`,
                ]
                  .filter(Boolean)
                  .join(' · ')
                const ip = typeof entry.metadata?.ip === 'string' ? entry.metadata.ip : '—'
                return (
                  <tr key={entry.id} className="border-b border-line last:border-0" data-testid="admin-log">
                    <td className="p-3.5 whitespace-nowrap tabular-nums text-text-muted">
                      {new Date(entry.insertedAt).toLocaleString(dateLocale())}
                    </td>
                    <td className="p-3.5 font-semibold text-text-primary">
                      {entry.actor?.displayName ?? entry.actor?.username ?? '—'}
                    </td>
                    <td className="p-3.5 text-text-normal">
                      {key ? t(key) : entry.action}
                      {about && <span className="ml-1.5 font-semibold text-text-primary">{about}</span>}
                    </td>
                    <td className="p-3.5 font-mono text-[11px] text-text-muted">{ip}</td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}
