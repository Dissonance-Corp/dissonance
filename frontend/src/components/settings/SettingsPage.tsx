/**
 * Page frame of a settings section (server and user settings): a header strip washed
 * with the section's colour (icon tile, title, one-line summary), then the body. Every
 * page shares one centred column, so headers, cards and tables all line up.
 */

import type { ReactNode } from 'react'
import type { LucideIcon } from 'lucide-react'

/** The one column width of every settings page (wide enough for the members table). */
export const SETTINGS_COLUMN = 'mx-auto max-w-[1100px] px-6 md:px-10'

export function SettingsHeader({
  icon: Icon,
  color,
  title,
  subtitle,
}: {
  icon: LucideIcon
  /** Hex colour of the section (#RRGGBB): tints the strip and the icon tile. */
  color: string
  title: string
  subtitle?: ReactNode
}) {
  return (
    <div
      className="border-b border-line"
      style={{ background: `linear-gradient(120deg, ${color}29, transparent 70%)` }}
    >
      <div className={`${SETTINGS_COLUMN} flex items-center gap-3.5 py-5 md:py-6`}>
        <span
          className="flex size-11 shrink-0 items-center justify-center rounded-xl"
          style={{ background: `${color}26`, color }}
        >
          <Icon size={22} />
        </span>
        <div className="min-w-0">
          <h2 className="text-xl font-extrabold text-text-primary truncate">{title}</h2>
          {subtitle && <p className="mt-0.5 text-sm text-text-secondary">{subtitle}</p>}
        </div>
      </div>
    </div>
  )
}

export function SettingsBody({ children }: { children: ReactNode }) {
  return <div className={`${SETTINGS_COLUMN} py-6 pb-28`}>{children}</div>
}

/** Height of the profile covers (server profile and "Minha Conta"): the same on both. */
export const SETTINGS_COVER = 'h-40 md:h-48'

/** A rounded panel of the settings pages. */
export const SETTINGS_CARD = 'rounded-xl border border-line bg-bg-column'
