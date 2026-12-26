/**
 * Admin "Ataques" tab (backend `Dissonance.Security`): what the server refused in the last hour,
 * minute by minute, the addresses causing the most trouble, how the server is doing, and
 * blocking an address. Refreshed every 10 seconds while open. The native app has the same tab
 * (`views/admin_security.rs`).
 */

import { useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Activity, Ban, Loader2, ShieldAlert, ShieldCheck, ShieldQuestion, Unlock } from 'lucide-react'
import {
  useAdminSecurity,
  useBlockIp,
  useUnblockIp,
  BLOCK_DURATIONS,
  type SecurityMinute,
  type SecurityStatus,
} from '@/hooks/useAdmin'
import { toast } from '@/stores/toastStore'
import { badOf } from '@/lib/securityStats'
import { errorMessage } from '@/lib/apiErrors'
import { dateLocale } from '@/i18n'


const KINDS = ['throttled', 'loginFailed', 'blocked', 'refused', 'socketRefused'] as const

const STATUS_LOOK: Record<SecurityStatus, { icon: typeof ShieldCheck; className: string }> = {
  calm: { icon: ShieldCheck, className: 'border-green-500/40 bg-green-500/10 text-green-400' },
  watch: { icon: ShieldQuestion, className: 'border-yellow-500/40 bg-yellow-500/10 text-yellow-400' },
  attack: { icon: ShieldAlert, className: 'border-red-500/50 bg-red-500/10 text-red-400' },
}

export function AdminSecurity() {
  const { t } = useTranslation()
  const { data, isLoading, isError } = useAdminSecurity()
  const unblock = useUnblockIp()
  const [blocking, setBlocking] = useState<string | null>(null)

  const failed = (e: unknown) => {
    const code = e instanceof Error ? e.message : ''
    const key = `admin.security.error.${code}`
    toast.error(t(key) !== key ? t(key) : (errorMessage(e) ?? t('admin.security.loadFailed')))
  }

  if (isLoading) {
    return (
      <div className="flex justify-center py-10">
        <Loader2 size={20} className="animate-spin text-text-muted" />
      </div>
    )
  }
  if (isError || !data) return <p className="py-10 text-center text-sm text-text-muted">{t('admin.security.loadFailed')}</p>

  const last5 = data.minutes.slice(-5)
  const look = STATUS_LOOK[data.status]
  const StatusIcon = look.icon

  return (
    <div className="space-y-5" data-testid="admin-security">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
        <div className="min-w-0">
          <h2 className="text-xl font-bold text-text-primary">{t('admin.security.title')}</h2>
          <p className="text-xs text-text-muted">{t('admin.security.hint')}</p>
        </div>
        <button
          onClick={() => setBlocking('')}
          className="flex shrink-0 items-center gap-2 rounded bg-bg-primary px-3 py-2 text-sm font-semibold text-text-normal transition-colors hover:bg-bg-active cursor-pointer"
        >
          <Ban size={16} />
          {t('admin.security.blockManual')}
        </button>
      </div>

      <div className={`flex items-start gap-3 rounded-lg border p-4 ${look.className}`} data-testid="security-status" data-status={data.status}>
        <StatusIcon size={22} className="mt-0.5 shrink-0" />
        <div className="min-w-0">
          <p className="font-bold">{t(`admin.security.status.${data.status}`)}</p>
          <p className="text-xs text-text-secondary">{t(`admin.security.status.${data.status}Hint`)}</p>
        </div>
      </div>

      <div className="grid grid-cols-2 gap-3 sm:grid-cols-5">
        {KINDS.map((k) => (
          <div key={k} className="rounded-lg border border-line bg-bg-secondary p-3">
            <p className="text-[11px] font-semibold text-text-muted">{t(`admin.security.kind.${k}`)}</p>
            <p className="mt-1 text-lg font-bold tabular-nums text-text-primary">{last5.reduce((n, m) => n + m[k], 0).toLocaleString(dateLocale())}</p>
          </div>
        ))}
      </div>
      <p className="-mt-3 text-[11px] text-text-muted">{t('admin.security.last5')}</p>

      <section className="rounded-lg border border-line bg-bg-secondary p-4">
        <h3 className="mb-3 text-sm font-bold text-text-primary">{t('admin.security.chart')}</h3>
        <MinuteBars minutes={data.minutes} value={(m) => m.requests} label={t('admin.security.legend.requests')} color="var(--color-brand, #5865f2)" />
        <MinuteBars minutes={data.minutes} value={badOf} label={t('admin.security.legend.bad')} color="#ed4245" />
      </section>

      <section className="space-y-2">
        <h3 className="text-sm font-bold text-text-primary">{t('admin.security.top')}</h3>
        {data.topIps.length === 0 ? (
          <p className="py-6 text-center text-sm text-text-muted">{t('admin.security.none')}</p>
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line bg-bg-surface">
            <table className="w-full min-w-[480px] border-collapse text-left text-xs">
              <thead>
                <tr className="border-b border-line bg-bg-secondary font-bold uppercase tracking-wider text-text-muted">
                  <th className="p-3">{t('admin.security.col.ip')}</th>
                  <th className="p-3 text-right">{t('admin.security.col.requests')}</th>
                  <th className="p-3 text-right">{t('admin.security.col.bad')}</th>
                  <th className="p-3" />
                </tr>
              </thead>
              <tbody>
                {data.topIps.map((ip) => (
                  <tr key={ip.ip} className="border-b border-line last:border-0" data-testid="security-ip">
                    <td className="p-3 font-mono text-text-normal">
                      {ip.ip}
                      {ip.ip === data.myIp && <span className="ml-2 rounded bg-bg-primary px-1.5 py-0.5 font-sans text-[10px] text-text-muted">{t('admin.security.you')}</span>}
                    </td>
                    <td className="p-3 text-right tabular-nums text-text-secondary">{ip.requests.toLocaleString(dateLocale())}</td>
                    <td className={`p-3 text-right font-bold tabular-nums ${ip.bad > 0 ? 'text-red-400' : 'text-text-muted'}`}>{ip.bad.toLocaleString(dateLocale())}</td>
                    <td className="p-3 text-right">
                      {ip.blocked ? (
                        <span className="text-[11px] font-semibold text-red-400">{t('admin.security.blocked')}</span>
                      ) : ip.ip !== data.myIp ? (
                        <button onClick={() => setBlocking(ip.ip)} className="rounded px-2 py-1 font-semibold text-red-400 hover:bg-red-500/10 cursor-pointer">
                          {t('admin.security.block')}
                        </button>
                      ) : null}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="space-y-2">
        <h3 className="text-sm font-bold text-text-primary">{t('admin.security.blocks')}</h3>
        {data.blocks.length === 0 ? (
          <p className="py-6 text-center text-sm text-text-muted">{t('admin.security.noBlocks')}</p>
        ) : (
          <ul className="divide-y divide-line rounded-lg border border-line bg-bg-surface">
            {data.blocks.map((b) => (
              <li key={b.ip} className="flex items-center gap-3 p-3 text-xs" data-testid="security-block">
                <div className="min-w-0 flex-1">
                  <p className="font-mono font-semibold text-text-primary">{b.ip}</p>
                  <p className="text-text-muted">
                    {b.until ? t('admin.security.until', { when: new Date(b.until).toLocaleString(dateLocale()) }) : t('admin.security.forever')}
                    {b.blockedBy ? ` · ${t('admin.security.by', { name: b.blockedBy })}` : ''}
                    {b.reason ? ` · ${b.reason}` : ''}
                  </p>
                </div>
                <button
                  onClick={() =>
                    unblock.mutate(b.ip, {
                      onSuccess: () => toast.success(t('admin.security.unblockedToast', { ip: b.ip })),
                      onError: failed,
                    })
                  }
                  disabled={unblock.isPending}
                  className="flex items-center gap-1.5 rounded px-2 py-1 font-semibold text-text-normal hover:bg-bg-active disabled:opacity-50 cursor-pointer"
                >
                  <Unlock size={14} />
                  {t('admin.security.unblock')}
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="space-y-2">
        <h3 className="flex items-center gap-2 text-sm font-bold text-text-primary">
          <Activity size={16} />
          {t('admin.security.server')}
        </h3>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <Stat label={t('admin.security.server.online')} value={data.server.online.toLocaleString(dateLocale())} />
          <Stat label={t('admin.security.server.memory')} value={`${data.server.memoryMb.toLocaleString(dateLocale())} MB`} />
          <Stat label={t('admin.security.server.queue')} value={`${data.server.runQueue} / ${data.server.schedulers}`} />
          <Stat label={t('admin.security.server.uptime')} value={t('admin.security.hours', { n: Math.floor(data.server.uptimeSeconds / 3600) })} />
        </div>
      </section>

      {blocking !== null && <BlockDialog initialIp={blocking} onClose={() => setBlocking(null)} onFailed={failed} />}
    </div>
  )
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-lg border border-line bg-bg-secondary p-3">
      <p className="text-[11px] font-semibold text-text-muted">{label}</p>
      <p className="mt-1 text-base font-bold tabular-nums text-text-primary">{value}</p>
    </div>
  )
}

/** One row of bars, a minute each, scaled to its own highest minute. */
function MinuteBars({ minutes, value, label, color }: { minutes: SecurityMinute[]; value: (m: SecurityMinute) => number; label: string; color: string }) {
  const values = minutes.map(value)
  const top = Math.max(1, ...values)
  const w = 600 / Math.max(1, values.length)
  return (
    <div className="mb-3 last:mb-0">
      <div className="mb-1 flex justify-between text-[11px] text-text-muted">
        <span>{label}</span>
        <span className="tabular-nums">{Math.max(...values, 0).toLocaleString(dateLocale())}</span>
      </div>
      <svg viewBox="0 0 600 48" preserveAspectRatio="none" className="h-12 w-full" role="img" aria-label={label}>
        {values.map((v, i) => {
          const h = v === 0 ? 0 : Math.max(1.5, (v / top) * 48)
          return <rect key={i} x={i * w + 0.5} y={48 - h} width={Math.max(1, w - 1)} height={h} fill={color} opacity={i >= values.length - 5 ? 1 : 0.7} />
        })}
      </svg>
    </div>
  )
}

function BlockDialog({ initialIp, onClose, onFailed }: { initialIp: string; onClose: () => void; onFailed: (e: unknown) => void }) {
  const { t } = useTranslation()
  const block = useBlockIp()
  const [ip, setIp] = useState(initialIp)
  const [minutes, setMinutes] = useState<number | null>(1440)
  const [reason, setReason] = useState('')

  const submit = (e: FormEvent) => {
    e.preventDefault()
    block.mutate(
      { ip: ip.trim(), minutes, reason },
      {
        onSuccess: () => {
          toast.success(t('admin.security.blockedToast', { ip: ip.trim() }))
          onClose()
        },
        onError: onFailed,
      },
    )
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" onClick={onClose}>
      <form onSubmit={submit} onClick={(e) => e.stopPropagation()} className="w-full max-w-md space-y-4 rounded-lg bg-bg-secondary p-5 shadow-xl" data-testid="security-block-dialog">
        <h3 className="text-lg font-bold text-text-primary">{t('admin.security.blockManual')}</h3>
        <label className="block space-y-1">
          <span className="text-xs font-bold uppercase text-text-muted">{t('admin.security.ip')}</span>
          <input value={ip} onChange={(e) => setIp(e.target.value)} autoFocus placeholder="203.0.113.5" className="w-full rounded bg-bg-tertiary px-3 py-2 font-mono text-sm text-text-normal outline-none" />
        </label>
        <div className="space-y-1">
          <span className="text-xs font-bold uppercase text-text-muted">{t('admin.security.for')}</span>
          <div className="grid grid-cols-2 gap-2">
            {BLOCK_DURATIONS.map((d) => (
              <button
                type="button"
                key={String(d)}
                onClick={() => setMinutes(d)}
                className={`rounded px-3 py-2 text-sm font-semibold cursor-pointer ${minutes === d ? 'bg-brand text-white' : 'bg-bg-tertiary text-text-normal hover:bg-bg-active'}`}
              >
                {t(`admin.security.duration.${d ?? 'forever'}`)}
              </button>
            ))}
          </div>
        </div>
        <label className="block space-y-1">
          <span className="text-xs font-bold uppercase text-text-muted">{t('admin.security.reason')}</span>
          <input value={reason} onChange={(e) => setReason(e.target.value)} maxLength={200} className="w-full rounded bg-bg-tertiary px-3 py-2 text-sm text-text-normal outline-none" />
        </label>
        <div className="flex justify-end gap-2">
          <button type="button" onClick={onClose} className="rounded px-4 py-2 text-sm font-semibold text-text-normal hover:bg-bg-active cursor-pointer">
            {t('common.cancel')}
          </button>
          <button type="submit" disabled={!ip.trim() || block.isPending} className="rounded bg-red-500 px-4 py-2 text-sm font-semibold text-white hover:bg-red-600 disabled:opacity-50 cursor-pointer">
            {t('admin.security.block')}
          </button>
        </div>
      </form>
    </div>
  )
}
