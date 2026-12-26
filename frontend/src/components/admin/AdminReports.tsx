/**
 * Admin "Denúncias" tab: reports of direct messages. The team doesn't read DMs: whoever
 * received a message reports it, and the report brings a copy of that message and the ones
 * before it. Opening a report and resolving it go to the "Registro" tab.
 */

import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { TFunction } from 'i18next'
import { ArrowLeft, CheckCircle, Flag, Globe, Loader2, Paperclip, Send } from 'lucide-react'
import {
  useAdminReport,
  useAdminReports,
  useResolveReport,
  usePassOnReport,
  type AdminReport,
  type ReportPerson,
} from '@/hooks/useAdmin'
import { dateLocale } from '@/i18n'
import { toast } from '@/stores/toastStore'
import { translateApiError, errorMessage } from '@/lib/apiErrors'
import { parseServerDate } from '@/lib/datetime'

type Status = 'open' | 'resolved'

function personName(p: ReportPerson | null, fallback: string): string {
  return p?.displayName ?? p?.username ?? fallback
}

/** "Against X, by Y", or "against X, from <instance>" for one another instance passed on. */
function against(report: AdminReport, gone: string, t: TFunction): string {
  return report.sourceDomain
    ? t('admin.reports.againstFrom', { reported: personName(report.reported, gone), domain: report.sourceDomain })
    : t('admin.reports.against', { reported: personName(report.reported, gone), reporter: personName(report.reporter, gone) })
}

function when(iso: string | null): string {
  // The server sends some times without a zone (UTC): parseServerDate reads them right.
  return iso ? parseServerDate(iso).toLocaleString(dateLocale()) : '—'
}

export function AdminReports() {
  const { t } = useTranslation()
  const [status, setStatus] = useState<Status>('open')
  const [openId, setOpenId] = useState<string | null>(null)
  const { data: reports = [], isLoading } = useAdminReports(status)

  if (openId) return <ReportDetail id={openId} onBack={() => setOpenId(null)} />

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="min-w-0">
          <h2 className="text-xl font-bold text-text-primary">{t('admin.reports.title')}</h2>
          <p className="text-xs text-text-muted">{t('admin.reports.hint')}</p>
        </div>
        <div className="inline-flex shrink-0 rounded bg-bg-primary p-0.5" role="tablist">
          {(['open', 'resolved'] as const).map((s) => (
            <button
              key={s}
              role="tab"
              aria-selected={status === s}
              onClick={() => setStatus(s)}
              className={`rounded px-3 py-1 text-xs font-semibold transition-colors cursor-pointer ${
                status === s ? 'bg-bg-active text-white' : 'text-text-muted hover:text-text-normal'
              }`}
            >
              {t(`admin.reports.status.${s}`)}
            </button>
          ))}
        </div>
      </div>

      {isLoading ? (
        <div className="flex justify-center py-10">
          <Loader2 size={20} className="animate-spin text-text-muted" />
        </div>
      ) : reports.length === 0 ? (
        <p className="py-10 text-center text-sm text-text-muted">{t(`admin.reports.none.${status}`)}</p>
      ) : (
        <ul className="space-y-2">
          {reports.map((r) => (
            <ReportRow key={r.id} report={r} onOpen={() => setOpenId(r.id)} />
          ))}
        </ul>
      )}
    </div>
  )
}

function ReportRow({ report, onOpen }: { report: AdminReport; onOpen: () => void }) {
  const { t } = useTranslation()
  const gone = t('admin.reports.deletedAccount')
  return (
    <li>
      <button
        onClick={onOpen}
        data-testid="admin-report"
        className="flex w-full items-start gap-3 rounded-lg border border-line bg-bg-secondary p-3 text-left transition-colors hover:bg-bg-active cursor-pointer"
      >
        <span
          className={`mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ${
            report.status === 'open' ? 'bg-danger/15 text-danger' : 'bg-bg-primary text-text-muted'
          }`}
        >
          {report.status === 'open' ? <Flag size={15} /> : <CheckCircle size={15} />}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block text-sm text-text-normal">
            {against(report, gone, t)}
          </span>
          <span className={`mt-0.5 block truncate text-xs ${report.reason ? 'text-text-secondary' : 'italic text-text-muted'}`}>
            {report.reason ?? t('admin.reports.noReason')}
          </span>
        </span>
        <span className="shrink-0 whitespace-nowrap text-[11px] tabular-nums text-text-muted">{when(report.insertedAt)}</span>
      </button>
    </li>
  )
}

function ReportDetail({ id, onBack }: { id: string; onBack: () => void }) {
  const { t } = useTranslation()
  const { data: report, isLoading } = useAdminReport(id)
  const resolve = useResolveReport()
  const passOn = usePassOnReport()
  const gone = t('admin.reports.deletedAccount')

  async function handlePassOn(domain: string) {
    try {
      await passOn.mutateAsync(id)
      toast.success(t('admin.reports.passedToast', { domain }))
    } catch (err) {
      toast.error(t('admin.reports.passOnFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  async function handleResolve() {
    try {
      await resolve.mutateAsync(id)
      toast.success(t('admin.reports.resolvedToast'))
    } catch (err) {
      toast.error(t('admin.reports.resolveFailed'), translateApiError(errorMessage(err), t('common.tryAgainSentence')))
    }
  }

  return (
    <div className="space-y-4" data-testid="admin-report-detail">
      <button
        onClick={onBack}
        className="inline-flex items-center gap-1.5 text-xs font-semibold text-text-muted hover:text-text-normal cursor-pointer"
      >
        <ArrowLeft size={14} /> {t('admin.reports.back')}
      </button>

      {isLoading || !report ? (
        <div className="flex justify-center py-10">
          <Loader2 size={20} className="animate-spin text-text-muted" />
        </div>
      ) : (
        <>
          <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div className="min-w-0">
              <h2 className="text-xl font-bold text-text-primary">
                {against(report, gone, t)}
              </h2>
              <p className="text-xs text-text-muted tabular-nums">{when(report.insertedAt)}</p>
            </div>
            {report.status === 'open' ? (
              <button
                onClick={() => void handleResolve()}
                disabled={resolve.isPending}
                className="inline-flex shrink-0 items-center gap-1.5 rounded bg-brand px-3 py-1.5 text-xs font-semibold text-white transition-colors hover:bg-brand-hover disabled:opacity-60 cursor-pointer"
              >
                {resolve.isPending ? <Loader2 size={14} className="animate-spin" /> : <CheckCircle size={14} />}
                {t('admin.reports.resolve')}
              </button>
            ) : (
              <span className="inline-flex shrink-0 items-center gap-1.5 rounded bg-bg-primary px-3 py-1.5 text-xs font-semibold text-text-muted">
                <CheckCircle size={14} />
                {t('admin.reports.resolvedBy', { name: personName(report.resolvedBy, gone), when: when(report.resolvedAt) })}
              </span>
            )}
          </div>

          {/* Across instances (docs/federation.md section 11). */}
          {(report.passOnTo || report.passedTo || report.sourceDomain) && (
            <div className="flex flex-col gap-2 rounded-lg border border-line bg-bg-secondary p-3 sm:flex-row sm:items-center sm:justify-between" data-testid="report-federation">
              <p className="flex min-w-0 items-start gap-2 text-xs text-text-secondary leading-relaxed">
                <Globe size={14} className="mt-0.5 shrink-0 text-text-muted" />
                <span>
                  {report.sourceDomain
                    ? t('admin.reports.fromHint', { domain: report.sourceDomain })
                    : report.passedTo
                      ? t('admin.reports.passedOn', { domain: report.passedTo, when: when(report.passedAt ?? null) })
                      : t('admin.reports.passOnHint', { name: personName(report.reported, gone), domain: report.passOnTo })}
                </span>
              </p>
              {report.passOnTo && (
                <button
                  onClick={() => void handlePassOn(report.passOnTo as string)}
                  disabled={passOn.isPending}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded bg-bg-active px-3 py-1.5 text-xs font-semibold text-text-normal transition-colors hover:bg-bg-hover disabled:opacity-60 cursor-pointer"
                >
                  {passOn.isPending ? <Loader2 size={14} className="animate-spin" /> : <Send size={14} />}
                  {t('admin.reports.passOn', { domain: report.passOnTo })}
                </button>
              )}
            </div>
          )}

          <div className="rounded-lg border border-line bg-bg-secondary p-3">
            <div className="text-[11px] font-bold uppercase tracking-wider text-text-muted">{t('admin.reports.reason')}</div>
            <p className={`mt-1 whitespace-pre-wrap break-words text-sm ${report.reason ? 'text-text-normal' : 'italic text-text-muted'}`}>
              {report.reason ?? t('admin.reports.noReason')}
            </p>
          </div>

          <div>
            <div className="text-[11px] font-bold uppercase tracking-wider text-text-muted">{t('admin.reports.copy')}</div>
            <p className="mt-0.5 text-xs text-text-muted">
              {t('admin.reports.copyHint')}
            </p>
            <ol className="mt-2 space-y-1 rounded-lg border border-line bg-bg-primary p-2">
              {(report.messages ?? []).map((m) => {
                const reported = m.id === report.messageId
                return (
                  <li
                    key={m.id}
                    data-testid={reported ? 'reported-message' : undefined}
                    className={`rounded-md px-2.5 py-1.5 ${reported ? 'border border-danger/60 bg-danger/10' : ''}`}
                  >
                    <div className="flex flex-wrap items-baseline gap-x-2">
                      <span className={`text-sm font-semibold ${m.authorId === report.reported?.id ? 'text-danger' : 'text-text-primary'}`}>
                        {m.authorName ?? gone}
                      </span>
                      <span className="text-[11px] tabular-nums text-text-muted">{when(m.insertedAt)}</span>
                      {m.editedAt && <span className="text-[10px] text-text-muted">{t('admin.reports.edited')}</span>}
                      {m.deleted && (
                        <span className="rounded bg-bg-active px-1 text-[10px] font-semibold text-text-muted">{t('admin.reports.deleted')}</span>
                      )}
                      {reported && (
                        <span className="rounded bg-danger px-1.5 text-[10px] font-bold text-white">{t('admin.reports.reportedMessage')}</span>
                      )}
                    </div>
                    {m.content && <p className="whitespace-pre-wrap break-words text-sm text-text-normal">{m.content}</p>}
                    {m.provided && <p className="text-[11px] italic text-text-muted">{t('admin.reports.provided')}</p>}
                    {m.encrypted && !m.content && (
                      <p className="text-xs italic text-text-muted">{t('admin.reports.encryptedNoText')}</p>
                    )}
                    {m.attachments.map((a, i) =>
                      a.url ? (
                        <a
                          key={i}
                          href={a.url}
                          target="_blank"
                          rel="noreferrer"
                          className="mt-0.5 inline-flex items-center gap-1 text-xs text-text-link hover:underline"
                        >
                          <Paperclip size={12} /> {a.filename ?? a.url}
                        </a>
                      ) : null,
                    )}
                  </li>
                )
              })}
            </ol>
          </div>
        </>
      )}
    </div>
  )
}
