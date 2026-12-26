/**
 * Admin "Federation" tab (docs/federation.md section 5): this instance's domain, mode and key
 * fingerprint, and the other instances it talks to — add (optionally with the fingerprint
 * their team gave), test the connection, allow, block, pause, trust a changed key, remove.
 * The native app has the same page in `views/admin.rs` (`federation`).
 */

import { useState, type FormEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { Copy, Globe, KeyRound, Loader2, Plus, RefreshCw, ShieldAlert, Trash2, Zap } from 'lucide-react'
import {
  useAddFederationPeer,
  useAdminFederation,
  usePingFederationPeer,
  useRemoveFederationPeer,
  useRotateFederationKey,
  useUpdateFederationPeer,
  type FederationPeer,
} from '@/hooks/useAdmin'
import { toast } from '@/stores/toastStore'
import { errorMessage } from '@/lib/apiErrors'
import { dateLocale } from '@/i18n'
import { federationReason } from '@/lib/federationReasons'

function when(iso: string | null) {
  return iso ? new Date(iso).toLocaleString(dateLocale()) : null
}

export function AdminFederation() {
  const { t, i18n } = useTranslation()
  const { data, isLoading } = useAdminFederation()
  const add = useAddFederationPeer()
  const update = useUpdateFederationPeer()
  const remove = useRemoveFederationPeer()
  const ping = usePingFederationPeer()
  const rotate = useRotateFederationKey()
  const [domain, setDomain] = useState('')
  const [fingerprint, setFingerprint] = useState('')

  const reason = (code: string | null | undefined) => federationReason(t, (k) => i18n.exists(k), code)

  if (isLoading || !data) {
    return (
      <div className="flex justify-center py-10">
        <Loader2 size={20} className="animate-spin text-text-muted" />
      </div>
    )
  }

  async function handleAdd(e: FormEvent) {
    e.preventDefault()
    const value = domain.trim()
    if (!value) return
    try {
      const { peer } = await add.mutateAsync({ domain: value, fingerprint })
      toast.success(t('admin.federation.added', { domain: peer.domain }))
      if (peer.lastError) toast.error(peer.domain, reason(peer.lastError))
      setDomain('')
      setFingerprint('')
    } catch (err) {
      toast.error(t('admin.federation.addFailed'), reason(errorMessage(err)))
    }
  }

  async function handlePing(peer: FederationPeer) {
    try {
      const result = await ping.mutateAsync(peer.domain)
      if (result.ok) toast.success(t('admin.federation.pingOk', { domain: peer.domain }))
      else toast.error(t('admin.federation.pingFailed', { domain: peer.domain }), reason(result.error ?? (result.status ? `http_${result.status}` : null)))
    } catch (err) {
      toast.error(t('admin.federation.pingFailed', { domain: peer.domain }), reason(errorMessage(err)))
    }
  }

  async function change(peer: FederationPeer, body: { status?: 'allowed' | 'blocked' | 'paused'; trustNewKey?: true }) {
    if (body.trustNewKey && !window.confirm(t('admin.federation.trustKeyConfirm', { domain: peer.domain }))) return
    try {
      await update.mutateAsync({ domain: peer.domain, ...body })
    } catch (err) {
      toast.error(t('admin.federation.changeFailed'), reason(errorMessage(err)))
    }
  }

  async function handleRemove(peer: FederationPeer) {
    if (!window.confirm(t('admin.federation.removeConfirm', { domain: peer.domain }))) return
    try {
      await remove.mutateAsync(peer.domain)
    } catch (err) {
      toast.error(t('admin.federation.changeFailed'), reason(errorMessage(err)))
    }
  }

  async function handleRotate() {
    if (!window.confirm(t('admin.federation.rotateConfirm'))) return
    try {
      await rotate.mutateAsync()
      toast.success(t('admin.federation.rotated'))
    } catch (err) {
      toast.error(t('admin.federation.rotateFailed'), reason(errorMessage(err)))
    }
  }

  async function copyFingerprint(text: string) {
    try {
      await navigator.clipboard.writeText(text)
      toast.success(t('admin.federation.copied'))
    } catch {
      /* the fingerprint stays on screen to copy by hand */
    }
  }

  const header = (
    <div className="min-w-0">
      <h2 className="text-xl font-bold text-text-primary">{t('admin.tab.federation')}</h2>
      <p className="text-xs text-text-muted">{t('admin.federation.hint')}</p>
    </div>
  )

  if (data.mode === 'off') {
    return (
      <div className="space-y-4">
        {header}
        <div className="flex gap-3 rounded-lg border border-line bg-bg-surface p-4" data-testid="federation-off">
          <Globe size={20} className="mt-0.5 shrink-0 text-text-muted" />
          <div className="min-w-0">
            <p className="text-sm font-semibold text-text-primary">{t('admin.federation.off.title')}</p>
            <p className="mt-1 text-xs text-text-muted break-words">{t('admin.federation.off.body')}</p>
          </div>
        </div>
      </div>
    )
  }

  return (
    <div className="space-y-4">
      {header}

      {/* This instance */}
      <div className="space-y-3 rounded-lg border border-line bg-bg-surface p-4">
        <div className="flex items-center justify-between gap-3">
          <p className="text-xs font-bold uppercase tracking-wider text-text-muted">{t('admin.federation.thisInstance')}</p>
          <button
            onClick={handleRotate}
            disabled={rotate.isPending}
            className="flex items-center gap-1.5 whitespace-nowrap rounded bg-bg-primary px-3 py-1.5 text-xs font-semibold text-text-normal transition-colors hover:bg-bg-active cursor-pointer disabled:opacity-50"
          >
            <RefreshCw size={13} />
            <span>{t('admin.federation.rotate')}</span>
          </button>
        </div>
        <dl className="grid gap-x-6 gap-y-2 text-xs sm:grid-cols-[auto_1fr]">
          <dt className="text-text-muted">{t('admin.federation.domain')}</dt>
          <dd className="min-w-0 break-all font-semibold text-text-primary">{data.domain}</dd>
          <dt className="text-text-muted">{t('admin.federation.modeLabel')}</dt>
          <dd className="text-text-normal">{t(`admin.federation.mode.${data.mode}`)}</dd>
          <dt className="text-text-muted">{t('admin.federation.fingerprint')}</dt>
          <dd className="min-w-0">
            <div className="flex items-start gap-2">
              <code className="min-w-0 break-all font-mono text-[11px] text-text-primary" data-testid="federation-fingerprint">
                {data.key?.fingerprint}
              </code>
              {data.key && (
                <button
                  onClick={() => copyFingerprint(data.key!.fingerprint)}
                  className="shrink-0 rounded p-1 text-text-muted transition-colors hover:bg-bg-primary hover:text-text-normal cursor-pointer"
                  title={t('admin.federation.copy')}
                  aria-label={t('admin.federation.copy')}
                >
                  <Copy size={13} />
                </button>
              )}
            </div>
            <p className="mt-1 text-[11px] text-text-muted">{t('admin.federation.fingerprintHint')}</p>
          </dd>
        </dl>
      </div>

      {/* Add an instance */}
      <form onSubmit={handleAdd} className="flex flex-col gap-2 lg:flex-row">
        <input
          value={domain}
          onChange={(e) => setDomain(e.target.value)}
          placeholder={t('admin.federation.add.domain')}
          aria-label={t('admin.federation.add.domain')}
          className="min-w-0 flex-1 rounded border border-bg-primary bg-bg-primary px-3.5 py-2 text-sm text-text-primary outline-none focus:border-brand"
        />
        <input
          value={fingerprint}
          onChange={(e) => setFingerprint(e.target.value)}
          placeholder={t('admin.federation.add.fingerprint')}
          aria-label={t('admin.federation.add.fingerprint')}
          className="min-w-0 flex-1 rounded border border-bg-primary bg-bg-primary px-3.5 py-2 font-mono text-xs text-text-primary outline-none focus:border-brand"
        />
        <button
          type="submit"
          disabled={!domain.trim() || add.isPending}
          className="flex items-center justify-center gap-1.5 whitespace-nowrap rounded bg-success px-4 py-2 text-sm font-semibold text-white transition-colors hover:bg-success-hover cursor-pointer disabled:opacity-50"
        >
          <Plus size={16} />
          <span>{t('admin.federation.add.submit')}</span>
        </button>
      </form>

      {/* The instances */}
      <div className="overflow-x-auto rounded-lg border border-line bg-bg-surface">
        <table className="w-full min-w-[640px] border-collapse text-left text-xs">
          <thead>
            <tr className="border-b border-line bg-bg-secondary font-bold uppercase tracking-wider text-text-muted">
              <th className="p-3.5">{t('admin.federation.col.instance')}</th>
              <th className="p-3.5">{t('admin.federation.col.status')}</th>
              <th className="p-3.5">{t('admin.federation.col.lastSeen')}</th>
              <th className="p-3.5 text-right">{t('admin.federation.col.action')}</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-line">
            {data.peers.length === 0 ? (
              <tr>
                <td colSpan={4} className="p-8 text-center text-text-muted">
                  {t('admin.federation.none')}
                </td>
              </tr>
            ) : (
              data.peers.map((peer) => (
                <PeerRow
                  key={peer.domain}
                  peer={peer}
                  reason={reason}
                  busy={update.isPending || ping.isPending || remove.isPending}
                  onPing={() => handlePing(peer)}
                  onStatus={(status) => change(peer, { status })}
                  onTrust={() => change(peer, { trustNewKey: true })}
                  onRemove={() => handleRemove(peer)}
                />
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  )
}

function PeerRow({
  peer,
  reason,
  busy,
  onPing,
  onStatus,
  onTrust,
  onRemove,
}: {
  peer: FederationPeer
  reason: (code: string | null | undefined) => string
  busy: boolean
  onPing: () => void
  onStatus: (status: 'allowed' | 'blocked' | 'paused') => void
  onTrust: () => void
  onRemove: () => void
}) {
  const { t } = useTranslation()
  const keyChanged = peer.status === 'paused' && peer.pausedReason === 'key_changed'
  const tone =
    peer.status === 'blocked' || keyChanged
      ? 'bg-danger/15 text-danger'
      : peer.status === 'paused'
        ? 'bg-warning/15 text-warning'
        : 'bg-success/15 text-text-success'
  const label = keyChanged ? t('admin.federation.status.keyChanged') : t(`admin.federation.status.${peer.status}`)
  const action = 'rounded px-2 py-1 font-semibold transition-colors cursor-pointer disabled:opacity-50'

  return (
    <tr className="align-top transition-colors hover:bg-bg-active" data-testid="federation-peer">
      <td className="p-3.5">
        <div className="flex items-center gap-2">
          <Globe size={15} className="shrink-0 text-text-muted" />
          <span className="min-w-0 break-all font-semibold text-text-primary">{peer.domain}</span>
        </div>
        {peer.name && <p className="mt-0.5 pl-[23px] text-text-muted">{peer.name}</p>}
        {peer.fingerprints.map((fp) => (
          <p key={fp} className="mt-1 flex items-start gap-1 pl-[23px] font-mono text-[10px] text-text-muted">
            <KeyRound size={11} className="mt-px shrink-0" />
            <span className="min-w-0 break-all">{fp}</span>
          </p>
        ))}
      </td>
      <td className="p-3.5">
        <span className={`inline-block whitespace-nowrap rounded-full px-2 py-0.5 text-[11px] font-semibold ${tone}`}>{label}</span>
        {keyChanged && (
          <p className="mt-1.5 flex max-w-[260px] items-start gap-1 text-[11px] text-danger">
            <ShieldAlert size={12} className="mt-px shrink-0" />
            <span>{t('admin.federation.keyChangedHint')}</span>
          </p>
        )}
        {peer.unreachableSince && (
          <p className="mt-1 text-[11px] text-warning">{t('admin.federation.unreachable', { date: when(peer.unreachableSince) })}</p>
        )}
        {peer.lastError && !keyChanged && <p className="mt-1 text-[11px] text-text-muted">{reason(peer.lastError)}</p>}
        {peer.pending > 0 && <p className="mt-1 text-[11px] text-text-muted">{t('admin.federation.pending', { count: peer.pending })}</p>}
      </td>
      <td className="whitespace-nowrap p-3.5 tabular-nums text-text-muted">{when(peer.lastSeenAt) ?? t('admin.federation.never')}</td>
      <td className="p-3.5">
        <div className="flex flex-wrap justify-end gap-1">
          <button onClick={onPing} disabled={busy} className={`${action} flex items-center gap-1 bg-bg-primary text-text-normal hover:bg-bg-active`}>
            <Zap size={12} />
            <span>{t('admin.federation.ping')}</span>
          </button>
          {keyChanged && (
            <button onClick={onTrust} disabled={busy} className={`${action} bg-danger/15 text-danger hover:bg-danger/25`}>
              {t('admin.federation.trustKey')}
            </button>
          )}
          {peer.status !== 'allowed' && !keyChanged && (
            <button onClick={() => onStatus('allowed')} disabled={busy} className={`${action} bg-bg-primary text-text-normal hover:bg-bg-active`}>
              {t('admin.federation.allow')}
            </button>
          )}
          {(peer.status === 'allowed' || peer.status === 'seen') && (
            <button onClick={() => onStatus('paused')} disabled={busy} className={`${action} bg-bg-primary text-text-normal hover:bg-bg-active`}>
              {t('admin.federation.pause')}
            </button>
          )}
          {peer.status !== 'blocked' && (
            <button onClick={() => onStatus('blocked')} disabled={busy} className={`${action} bg-bg-primary text-danger hover:bg-bg-active`}>
              {t('admin.federation.block')}
            </button>
          )}
          <button
            onClick={onRemove}
            disabled={busy}
            className="rounded p-1.5 text-text-muted transition-colors hover:bg-bg-primary hover:text-danger cursor-pointer disabled:opacity-50"
            title={t('admin.federation.remove')}
            aria-label={t('admin.federation.remove')}
          >
            <Trash2 size={14} />
          </button>
        </div>
      </td>
    </tr>
  )
}
