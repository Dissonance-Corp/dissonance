import type { Colors } from '@/theme/colorMath'

/**
 * A little window of the app in a theme's colors: the server rail, the channel list, two
 * messages (one mentioning you), the message box and a button in the accent. Drawn from the
 * colors themselves, so it shows any theme without putting it on the page.
 */
export function ThemePreview({ colors, radius = 8, className = '' }: { colors: Colors; radius?: number; className?: string }) {
  const c = (token: string, fallback: string) => colors[token] ?? fallback
  const r = (px: number) => `${Math.round((px * Math.min(Math.max(radius, 0), 24)) / 8)}px`
  return (
    <div
      aria-hidden
      className={`flex overflow-hidden ${className}`}
      style={{ background: c('bg-primary', '#1B1C20'), borderRadius: r(10) }}
    >
      {/* Rail: servers. */}
      <div className="flex w-[14%] min-w-4 flex-col items-center gap-1.5 py-2" style={{ background: c('bg-rail', '#0E0F11') }}>
        <span className="size-3.5 rounded-full" style={{ background: c('accent', '#7667F5') }} />
        <span className="size-3.5 rounded-full" style={{ background: c('bg-surface', '#2B2D33') }} />
        <span className="size-3.5 rounded-full" style={{ background: c('bg-surface', '#2B2D33') }} />
      </div>
      {/* Channels, one selected. */}
      <div className="flex w-[26%] flex-col gap-1.5 px-1.5 py-2" style={{ background: colors['el-sidebar'] ?? c('bg-column', '#141518'), borderRight: `1px solid ${c('line', '#23252A')}` }}>
        <span className="h-1.5 w-3/4" style={{ background: c('text-muted', '#858B98'), borderRadius: r(2) }} />
        <span className="flex h-3 items-center px-1" style={{ background: c('bg-active', '#34363E'), borderRadius: r(3) }}>
          <span className="h-1.5 w-2/3" style={{ background: c('text-primary', '#F2F3F5'), borderRadius: r(2) }} />
        </span>
        <span className="h-1.5 w-1/2" style={{ background: c('text-secondary', '#B5BAC3'), borderRadius: r(2) }} />
        <span className="h-1.5 w-2/3" style={{ background: c('text-secondary', '#B5BAC3'), borderRadius: r(2) }} />
      </div>
      {/* Chat. */}
      <div className="flex flex-1 flex-col gap-2 p-2">
        <div className="flex gap-1.5">
          <span className="size-3.5 shrink-0 rounded-full" style={{ background: c('success', '#35C98A') }} />
          <span className="flex flex-1 flex-col gap-1">
            <span className="h-1.5 w-1/3" style={{ background: c('text-primary', '#F2F3F5'), borderRadius: r(2) }} />
            <span className="h-1.5 w-5/6" style={{ background: c('text-normal', '#DBDEE1'), borderRadius: r(2) }} />
          </span>
        </div>
        <div className="flex gap-1.5">
          <span className="size-3.5 shrink-0 rounded-full" style={{ background: c('warning', '#F4B942') }} />
          <span className="flex flex-1 flex-col gap-1">
            <span className="h-1.5 w-1/4" style={{ background: c('text-primary', '#F2F3F5'), borderRadius: r(2) }} />
            <span className="flex items-center gap-1">
              <span className="h-2 w-6 px-0.5" style={{ background: c('accent', '#7667F5'), opacity: 0.35, borderRadius: r(2) }} />
              <span className="h-1.5 w-1/2" style={{ background: c('text-normal', '#DBDEE1'), borderRadius: r(2) }} />
            </span>
          </span>
        </div>
        <div className="mt-auto flex items-center gap-1 px-1.5 py-1" style={{ background: c('bg-field', '#1E1F23'), border: `1px solid ${c('border-subtle', '#2B2D33')}`, borderRadius: r(6) }}>
          <span className="h-1.5 flex-1" style={{ background: c('text-muted', '#858B98'), opacity: 0.6, borderRadius: r(2) }} />
          <span className="h-2.5 w-5" style={{ background: colors['el-send'] ?? c('accent', '#7667F5'), borderRadius: r(4) }} />
        </div>
      </div>
    </div>
  )
}
