/**
 * BiDashboard — the "Painel (BI)" tab of the admin area, on the daily aggregates of
 * `GET /api/admin/analytics/v2` (docs/analytics.md).
 *
 * One row of filters above everything (server, period); every number below answers to it and is
 * compared with the period of the same length right before. Charts are ECharts on canvas
 * (`bi/EChart`), each with a table or a written summary beside it, so nothing is readable only by
 * hovering.
 */

import { useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { ArrowDownRight, ArrowUpRight, Minus, RefreshCw } from 'lucide-react'
import { dateLocale } from '@/i18n'
import { getStatusLabel } from '@/stores/presenceStore'
import { useAnalyticsReport, type AnalyticsReport, type DailyPoint, type Kpi } from '@/hooks/useAnalyticsReport'
import { formatBytes, formatDay, formatNumber, formatPlayHours, STATUS_COLOR } from '@/lib/analytics'
import { change, formatMinutes, periodStats, presetRange } from '@/lib/biPeriod'
import { RankList } from './charts'
import { EChart } from './bi/EChart'
import { busiest, dailyChartOption, heatmapOption } from './bi/chartOptions'
import { useChartTokens } from './bi/chartTheme'
import { PeriodFilter, ServerFilter, type BiServer } from './bi/Filters'

type Metric = 'messages' | 'activeUsers' | 'voiceMinutes' | 'voiceUsers' | 'newMembers' | 'directMessages'

function Card({ title, hint, children, className = '', action }: { title: string; hint?: string; children: React.ReactNode; className?: string; action?: React.ReactNode }) {
  return (
    <section className={`rounded-lg border border-line bg-bg-surface p-4 ${className}`}>
      <div className="mb-3 flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h3 className="text-[11px] font-bold uppercase tracking-wider text-text-muted">{title}</h3>
          {hint && <p className="mt-0.5 text-xs text-text-muted">{hint}</p>}
        </div>
        {action}
      </div>
      {children}
    </section>
  )
}

/** A KPI: the number, and how it moved from the previous period (icon + words, never color alone). */
function KpiTile({ label, kpi, format, testId }: { label: string; kpi: Kpi; format: (n: number) => string; testId: string }) {
  const { t } = useTranslation()
  const c = change(kpi.value, kpi.previous)
  const [Icon, tone, text] =
    c.kind === 'up'
      ? [ArrowUpRight, 'text-text-success', t('analytics.bi.change.up', { percent: c.percent })]
      : c.kind === 'down'
        ? [ArrowDownRight, 'text-text-danger', t('analytics.bi.change.down', { percent: c.percent })]
        : [Minus, 'text-text-muted', t(`analytics.bi.change.${c.kind}`)]
  return (
    <div className="rounded-lg border border-line bg-bg-surface p-4" data-testid={testId}>
      <p className="text-[11px] font-bold uppercase tracking-wider text-text-muted">{label}</p>
      <p className="mt-1.5 text-xl font-bold text-text-primary sm:text-2xl">{format(kpi.value)}</p>
      <p className="mt-1 flex items-start gap-1 text-xs text-text-secondary" title={`${t('analytics.bi.daily.previous')}: ${format(kpi.previous)}`}>
        <Icon size={14} className={`mt-px shrink-0 ${tone}`} aria-hidden />
        <span>{text}</span>
      </p>
    </div>
  )
}

/** Short weekday names, Monday first, in the UI language (Jan 5, 2026 was a Monday). */
function useWeekdayNames(): string[] {
  const locale = dateLocale()
  return useMemo(
    () => Array.from({ length: 7 }, (_, i) => new Date(Date.UTC(2026, 0, 5 + i)).toLocaleDateString(locale, { weekday: 'short', timeZone: 'UTC' })),
    [locale]
  )
}

/** Averages and records of the series on the chart: the mean per day, the peak day, the best weekday. */
function StatsLine({ points, format }: { points: { date: string; value: number }[]; format: (n: number) => string }) {
  const { t } = useTranslation()
  const weekdays = useWeekdayNames()
  const s = periodStats(points)
  const round = (n: number) => Math.round(n * 10) / 10
  return (
    <ul className="mb-3 flex flex-wrap gap-x-5 gap-y-1 text-xs text-text-secondary" data-testid="bi-stats">
      <li>{t('analytics.bi.stats.average', { value: format(round(s.average)) })}</li>
      {s.peak && <li>{t('analytics.bi.stats.peak', { value: format(s.peak.value), day: formatDay(s.peak.date) })}</li>}
      {s.bestWeekday && (
        <li>{t('analytics.bi.stats.bestWeekday', { weekday: weekdays[s.bestWeekday.weekday - 1], value: format(round(s.bestWeekday.average)) })}</li>
      )}
    </ul>
  )
}

function DailyCard({ report, metrics }: { report: AnalyticsReport; metrics: Metric[] }) {
  const { t } = useTranslation()
  const tokens = useChartTokens()
  const [metric, setMetric] = useState<Metric>('messages')
  const [asTable, setAsTable] = useState(false)
  const shown = metrics.includes(metric) ? metric : 'messages'
  const locale = dateLocale()
  const format = shown === 'voiceMinutes' ? (n: number) => formatMinutes(Math.round(n), locale) : formatNumber
  const value = (p: DailyPoint) => p[shown] ?? 0
  const label = metricLabel(shown, report, t)

  const option = useMemo(
    () =>
      dailyChartOption({
        labels: report.daily.map((p) => formatDay(p.date)),
        values: report.daily.map(value),
        previous: { labels: report.previousDaily.map((p) => formatDay(p.date)), values: report.previousDaily.map(value) },
        names: { current: t('analytics.bi.daily.current'), previous: t('analytics.bi.daily.previous') },
        format,
        tokens,
        ariaLabel: `${t('analytics.bi.daily.title')}: ${label}`,
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [report, shown, tokens, t]
  )

  return (
    <Card
      title={t('analytics.bi.daily.title')}
      className="lg:col-span-2"
      action={
        <button type="button" onClick={() => setAsTable(!asTable)} className="shrink-0 text-xs font-semibold text-text-link hover:underline cursor-pointer">
          {t(asTable ? 'analytics.bi.daily.showChart' : 'analytics.bi.daily.showTable')}
        </button>
      }
    >
      <div role="radiogroup" aria-label={t('analytics.bi.daily.metric')} className="mb-3 flex flex-wrap gap-1">
        {metrics.map((m) => (
          <button
            key={m}
            type="button"
            role="radio"
            aria-checked={shown === m}
            onClick={() => setMetric(m)}
            className={`h-7 rounded-md px-2.5 text-xs font-semibold transition-colors cursor-pointer ${
              shown === m ? 'bg-brand text-white' : 'bg-bg-primary text-text-secondary hover:text-text-primary'
            }`}
          >
            {metricLabel(m, report, t)}
          </button>
        ))}
      </div>
      <StatsLine points={report.daily.map((p) => ({ date: p.date, value: value(p) }))} format={format} />
      {asTable ? (
        <div className="max-h-[260px] overflow-auto rounded-md border border-line">
          <table className="w-full text-xs">
            <thead className="sticky top-0 bg-bg-surface text-left text-text-muted">
              <tr>
                <th className="px-3 py-2 font-semibold">{t('analytics.bi.daily.day')}</th>
                <th className="px-3 py-2 text-right font-semibold">{t('analytics.bi.daily.current')}</th>
                <th className="px-3 py-2 text-right font-semibold">{t('analytics.bi.daily.previous')}</th>
              </tr>
            </thead>
            <tbody className="tabular-nums">
              {report.daily.map((p, i) => (
                <tr key={p.date} className="border-t border-line">
                  <td className="px-3 py-1.5 text-text-normal">{formatDay(p.date)}</td>
                  <td className="px-3 py-1.5 text-right font-semibold text-text-primary">{format(value(p))}</td>
                  <td className="px-3 py-1.5 text-right text-text-secondary">{report.previousDaily[i] ? format(value(report.previousDaily[i])) : '—'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <EChart option={option} height={260} testId="bi-daily-chart" />
      )}
    </Card>
  )
}

function HeatmapCard({ report }: { report: AnalyticsReport }) {
  const { t } = useTranslation()
  const tokens = useChartTokens()
  const locale = dateLocale()
  const weekdays = useWeekdayNames()
  const [kind, setKind] = useState<'messages' | 'voice'>('messages')
  const voice = kind === 'voice'
  const when = (weekday: number, hour: number) => `${weekdays[weekday - 1]} ${String(hour).padStart(2, '0')}h`
  // One grid for both: the voice cells carry their minutes where the chart reads "messages".
  const cells = useMemo(
    () => (voice ? (report.voiceHeatmap ?? []).map((c) => ({ weekday: c.weekday, hour: c.hour, messages: c.minutes })) : report.heatmap),
    [voice, report.heatmap, report.voiceHeatmap]
  )
  const format = (n: number) => (voice ? formatMinutes(n, locale) : `${formatNumber(n)} ${t('analytics.bi.kpi.messages').toLowerCase()}`)
  const top = busiest(cells)

  const option = useMemo(
    () =>
      heatmapOption({
        cells,
        weekdayNames: weekdays,
        less: t('analytics.bi.heatmap.less'),
        more: t('analytics.bi.heatmap.more'),
        cellLabel: (w, h, n) => `${when(w, h)}: ${format(n)}`,
        tokens,
        ariaLabel: t(voice ? 'analytics.bi.heatmap.voiceHint' : 'analytics.bi.heatmap.hint'),
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [cells, weekdays, tokens, t, voice]
  )

  return (
    <Card title={t('analytics.bi.heatmap.title')} hint={t(voice ? 'analytics.bi.heatmap.voiceHint' : 'analytics.bi.heatmap.hint')} className="lg:col-span-2">
      <div role="radiogroup" aria-label={t('analytics.bi.heatmap.show')} className="mb-3 flex flex-wrap gap-1">
        {(['messages', 'voice'] as const).map((k) => (
          <button
            key={k}
            type="button"
            role="radio"
            aria-checked={kind === k}
            onClick={() => setKind(k)}
            className={`h-7 rounded-md px-2.5 text-xs font-semibold transition-colors cursor-pointer ${
              kind === k ? 'bg-brand text-white' : 'bg-bg-primary text-text-secondary hover:text-text-primary'
            }`}
          >
            {t(k === 'voice' ? 'analytics.bi.kpi.voiceTime' : 'analytics.bi.kpi.messages')}
          </button>
        ))}
      </div>
      {top ? (
        <>
          <EChart option={option} height={250} testId="bi-heatmap" />
          <p className="mt-2 text-xs text-text-secondary" data-testid="bi-busiest">
            {t('analytics.bi.heatmap.busiest', { when: `${when(top.weekday, top.hour)} (${voice ? formatMinutes(top.messages, locale) : formatNumber(top.messages)})` })}
          </p>
        </>
      ) : (
        <p className="py-6 text-center text-xs text-text-muted">{t(voice ? 'analytics.bi.heatmap.noVoice' : 'analytics.noMessages')}</p>
      )}
    </Card>
  )
}

function OnlineCard({ report }: { report: AnalyticsReport }) {
  const { t } = useTranslation()
  const o = report.online
  return (
    <Card title={t('analytics.onlineNowCount', { n: o.total })} hint={t('analytics.inVoiceCount', { n: o.inVoice })}>
      {o.users.length === 0 ? (
        <p className="py-2 text-xs text-text-muted">{t('analytics.nobodyOnline')}</p>
      ) : (
        <>
          <div className="mb-3 flex flex-wrap gap-x-3 gap-y-1 text-xs text-text-secondary">
            {o.byStatus.map((s) => (
              <span key={s.status} className="flex items-center gap-1.5">
                <span className="h-2 w-2 rounded-full" style={{ background: STATUS_COLOR[s.status] ?? '#949ba4' }} aria-hidden />
                {getStatusLabel(s.status)}: {s.count}
              </span>
            ))}
          </div>
          <ul className="max-h-[200px] space-y-1.5 overflow-y-auto">
            {o.users.map((u) => (
              <li key={u.id} className="flex items-center gap-2 text-xs">
                <Avatar.Root className="block h-6 w-6 shrink-0 overflow-hidden rounded-full bg-bg-primary">
                  <PersonImage src={u.avatarUrl ?? undefined} alt="" className="h-full w-full object-cover" />
                  <Avatar.Fallback className="flex h-full w-full items-center justify-center bg-brand text-[10px] font-bold text-white">
                    {(u.displayName ?? '?')[0]?.toUpperCase()}
                  </Avatar.Fallback>
                </Avatar.Root>
                <span className="min-w-0 flex-1 truncate text-text-normal">{u.displayName}</span>
                {u.inVoice && <span className="shrink-0 text-[11px] text-text-muted">{t('analytics.inVoice')}</span>}
                <span className="h-2 w-2 shrink-0 rounded-full" style={{ background: STATUS_COLOR[u.status] ?? '#949ba4' }} title={getStatusLabel(u.status)} />
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  )
}

function metricLabel(m: Metric, report: AnalyticsReport, t: (k: string) => string): string {
  if (m === 'newMembers') return t(report.server ? 'analytics.bi.kpi.newMembers' : 'analytics.bi.kpi.signups')
  if (m === 'voiceMinutes') return t('analytics.bi.kpi.voiceTime')
  if (m === 'voiceUsers') return t('analytics.bi.kpi.voiceUsers')
  return t(`analytics.bi.kpi.${m}`)
}

export function BiDashboard() {
  const { t } = useTranslation()
  const [range, setRange] = useState(() => presetRange('30d'))
  const [server, setServer] = useState<BiServer | null>(null)
  const query = useAnalyticsReport({ ...range, serverId: server?.id ?? null })
  const report = query.data
  const locale = dateLocale()

  const filters = (
    <div className="flex flex-wrap items-center gap-2" role="group" aria-label={t('analytics.bi.filters')}>
      <ServerFilter value={server} onChange={setServer} />
      <PeriodFilter from={range.from} to={range.to} onChange={setRange} />
      <span className="ml-auto flex items-center gap-2 text-xs text-text-muted">
        {query.dataUpdatedAt > 0 &&
          t('analytics.updatedAt', { time: new Date(query.dataUpdatedAt).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' }) })}
        <button
          type="button"
          onClick={() => void query.refetch()}
          className="rounded-md p-1.5 text-text-secondary hover:bg-bg-active hover:text-text-primary cursor-pointer"
          title={t('analytics.refreshNow')}
          aria-label={t('analytics.refreshNow')}
        >
          <RefreshCw size={14} className={query.isFetching ? 'animate-spin' : ''} />
        </button>
      </span>
    </div>
  )

  if (!report) {
    return (
      <div className="space-y-4">
        {filters}
        <p className="py-10 text-center text-sm text-text-muted">{t(query.isError ? 'analytics.loadFailed' : 'analytics.loading')}</p>
      </div>
    )
  }

  const k = report.kpis
  const minutes = (n: number) => formatMinutes(n, locale)
  const platform = report.server === null
  const metrics: Metric[] = [
    'messages',
    'activeUsers',
    'voiceMinutes',
    ...(report.daily.some((p) => p.voiceUsers !== undefined) ? (['voiceUsers'] as Metric[]) : []),
    'newMembers',
    ...(platform ? (['directMessages'] as Metric[]) : []),
  ]
  const pending = report.rolledUpFrom !== null && report.period.from < report.rolledUpFrom

  return (
    // While a new filter loads, the last report stays, dimmed: no layout jump.
    <div className={`space-y-4 transition-opacity ${query.isPlaceholderData ? 'opacity-60' : ''}`} aria-busy={query.isFetching}>
      <p className="text-sm text-text-muted">{t('analytics.bi.subtitle')}</p>
      {filters}

      {pending && (
        <p role="status" className="rounded-md border border-line bg-bg-primary px-3 py-2 text-xs text-text-secondary">
          {t('analytics.bi.historyPending', { date: formatDay(report.rolledUpFrom!) })}
        </p>
      )}

      <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
        <KpiTile testId="kpi-messages" label={t('analytics.bi.kpi.messages')} kpi={k.messages} format={formatNumber} />
        <KpiTile testId="kpi-active" label={t('analytics.bi.kpi.activeUsers')} kpi={k.activeUsers} format={formatNumber} />
        <KpiTile testId="kpi-avg-active" label={t('analytics.bi.kpi.avgDailyActive')} kpi={k.avgDailyActive} format={(n) => formatNumber(Math.round(n * 10) / 10)} />
        <KpiTile
          testId="kpi-new-members"
          label={t(platform ? 'analytics.bi.kpi.signups' : 'analytics.bi.kpi.newMembers')}
          kpi={k.newMembers}
          format={formatNumber}
        />
        <KpiTile testId="kpi-voice-time" label={t('analytics.bi.kpi.voiceTime')} kpi={k.voiceMinutes} format={minutes} />
        <KpiTile testId="kpi-voice-users" label={t('analytics.bi.kpi.voiceUsers')} kpi={k.voiceUsers} format={formatNumber} />
        {platform && k.directMessages.value !== null && (
          <KpiTile
            testId="kpi-dms"
            label={t('analytics.bi.kpi.directMessages')}
            kpi={{ value: k.directMessages.value, previous: k.directMessages.previous ?? 0 }}
            format={formatNumber}
          />
        )}
      </div>

      <div className="grid gap-4 lg:grid-cols-3">
        <DailyCard report={report} metrics={metrics} />
        <OnlineCard report={report} />
        <HeatmapCard report={report} />
        <Card title={t('analytics.bi.topVoiceChannels')}>
          <RankList
            items={report.topVoiceChannels.map((c) => ({
              key: c.id,
              label: c.deleted ? t('analytics.bi.deleted') : c.name ?? '',
              sub: [platform ? c.server : null, t('analytics.bi.peopleCount', { n: formatNumber(c.people) })].filter(Boolean).join(' · '),
              value: c.minutes,
              display: minutes(c.minutes),
            }))}
          />
        </Card>
      </div>

      <div className="grid gap-4 lg:grid-cols-2">
        {report.topVoiceUsers && (
          <Card title={t('analytics.bi.topVoiceUsers')}>
            <RankList
              items={report.topVoiceUsers.map((u) => ({
                key: u.id,
                label: u.deleted || !u.displayName ? t('analytics.bi.deleted') : u.displayName,
                sub: t('analytics.bi.voiceDays', { n: formatNumber(u.activeDays) }),
                value: u.minutes,
                display: minutes(u.minutes),
              }))}
            />
          </Card>
        )}
        <Card title={t('analytics.topChannels')}>
          <RankList
            items={report.topChannels.map((c) => ({
              key: c.id,
              label: c.deleted ? t('analytics.bi.deleted') : `#${c.name}`,
              sub: platform ? c.server ?? undefined : undefined,
              value: c.messages,
              display: formatNumber(c.messages),
            }))}
          />
        </Card>
        <Card title={t('analytics.topPeople')}>
          <RankList
            items={report.topUsers.map((u) => ({
              key: u.id,
              label: u.displayName ?? t('analytics.bi.deleted'),
              sub: t('analytics.bi.activeDays', { n: formatNumber(u.activeDays) }),
              value: u.messages,
              display: formatNumber(u.messages),
            }))}
          />
        </Card>
        {platform && (
          <Card title={t('analytics.topServers')}>
            <RankList
              items={report.topServers.map((s) => ({
                key: s.id,
                label: s.deleted ? t('analytics.bi.deleted') : s.name ?? '',
                sub: `${t('analytics.bi.kpi.activeUsers')}: ${formatNumber(s.activeUsers)} · ${t('analytics.bi.membersCount', { n: formatNumber(s.members) })}`,
                value: s.messages,
                display: formatNumber(s.messages),
              }))}
            />
          </Card>
        )}
        <Card title={t('analytics.topGames')}>
          <RankList
            empty={t('analytics.noGames')}
            items={report.topGames.map((g) => ({
              key: g.name,
              label: g.name,
              sub: t('analytics.players', { count: g.players }),
              value: g.totalSeconds,
              display: formatPlayHours(g.totalSeconds),
            }))}
          />
        </Card>
      </div>

      <Card title={t('analytics.bi.now')}>
        <ul className="flex flex-wrap gap-x-6 gap-y-1 text-sm text-text-normal" data-testid="bi-totals">
          {report.totals.users !== undefined && <li>{t('analytics.bi.users', { n: formatNumber(report.totals.users) })}</li>}
          {report.totals.members !== undefined && <li>{t('analytics.bi.membersCount', { n: formatNumber(report.totals.members) })}</li>}
          {report.totals.servers !== undefined && <li>{t('analytics.bi.serversCount', { n: formatNumber(report.totals.servers) })}</li>}
          <li>{t('analytics.bi.channels', { text: formatNumber(report.totals.textChannels), voice: formatNumber(report.totals.voiceChannels) })}</li>
          <li>{t('analytics.bi.storage', { files: formatNumber(report.totals.storage.files), size: formatBytes(report.totals.storage.bytes) })}</li>
        </ul>
      </Card>

      <p className="text-[11px] text-text-muted">{t('analytics.bi.note')}</p>
    </div>
  )
}
