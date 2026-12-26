/**
 * Ranking bars for the admin BI: plain HTML (text first, the bar only shows the proportion), one
 * color for every list (the bar is a magnitude, not an identity).
 */

import i18n from '@/i18n'

function niceMax(max: number): number {
  return Math.max(1, max)
}

/** Horizontal ranking bars. */
export function RankList({
  items,
  color = 'var(--color-brand)',
  empty = i18n.t('analytics.noData'),
}: {
  items: { key: string; label: string; sub?: string; value: number; display: string }[]
  color?: string
  empty?: string
}) {
  if (items.length === 0) return <p className="text-xs text-text-muted py-2">{empty}</p>
  const max = niceMax(Math.max(...items.map((i) => i.value)))

  return (
    <ul className="space-y-2.5">
      {items.map((item, idx) => (
        <li key={item.key}>
          <div className="flex items-baseline justify-between gap-3 text-xs mb-1">
            <span className="min-w-0 truncate text-text-normal">
              <span className="text-text-muted mr-1.5">{idx + 1}.</span>
              {item.label}
              {item.sub && <span className="text-text-muted"> · {item.sub}</span>}
            </span>
            <span className="shrink-0 font-semibold text-text-primary">{item.display}</span>
          </div>
          <div className="h-1.5 rounded-full bg-bg-primary overflow-hidden">
            <div className="h-full rounded-full" style={{ width: `${(item.value / max) * 100}%`, background: color }} />
          </div>
        </li>
      ))}
    </ul>
  )
}
