/**
 * Icon rail of the settings modals, drawn exactly like the server list (ServerSidebar):
 * 72px column, 48px keys with 10px corners, the white pill on the left edge (tall when
 * active, peeking on hover) and 32px dividers. Switching between the app and the
 * settings then keeps the same column under the cursor.
 */

import type { ReactNode } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import type { LucideIcon } from 'lucide-react'

/** The rail column itself (same width, padding and gap as the server list). */
export function SettingsRail({ children, className = '' }: { children: ReactNode; className?: string }) {
  return (
    <nav className={`w-[72px] shrink-0 flex-col items-center gap-2 py-3 bg-bg-rail border-r border-line select-none ${className}`}>
      {children}
    </nav>
  )
}

/** Thin line between groups, like the one under the DMs key in the server list. */
export function RailDivider() {
  return <div className="w-8 h-[2px] shrink-0 mx-auto rounded my-0.5 bg-line max-md:w-[2px] max-md:h-8 max-md:my-0 max-md:mx-0.5" aria-hidden="true" />
}

const TONE = {
  normal: 'bg-bg-surface text-text-secondary hover:bg-brand hover:text-white',
  brand: 'bg-brand/15 text-text-brand hover:bg-brand hover:text-white',
  danger: 'bg-bg-surface text-text-danger hover:bg-danger hover:text-white',
} as const

export function RailKey({
  icon: Icon,
  label,
  active = false,
  tone = 'normal',
  onClick,
  close = false,
  badge = 0,
}: {
  icon: LucideIcon
  label: string
  active?: boolean
  tone?: keyof typeof TONE
  onClick?: () => void
  /** Closes the modal (wraps the key in Dialog.Close). */
  close?: boolean
  /** Something waiting there (a red count on the key). */
  badge?: number
}) {
  const button = (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      aria-current={active ? 'page' : undefined}
      title={label}
      className={`relative w-12 h-12 shrink-0 rounded-[10px] flex items-center justify-center transition-all duration-200 cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-brand ${
        active ? 'bg-brand text-white ring-2 ring-brand ring-offset-2 ring-offset-bg-rail' : TONE[tone]
      }`}
    >
      <Icon size={22} />
      {badge > 0 && (
        <span className="absolute -top-1 -right-1 min-w-[18px] h-[18px] px-1 rounded-full bg-danger text-white text-[10px] font-extrabold tabular-nums flex items-center justify-center ring-2 ring-bg-rail">
          {badge > 99 ? '99+' : badge}
        </span>
      )}
    </button>
  )
  return (
    <div className="relative group flex items-center justify-center w-full max-md:w-auto">
      {/* Sliding white pill on the left edge, as in the server list. */}
      <span
        className={`absolute left-0 w-1 bg-white rounded-r transition-all duration-200 max-md:hidden ${
          active ? 'h-10 opacity-100' : 'h-2 opacity-0 group-hover:opacity-100 group-hover:h-5'
        }`}
      />
      {close ? <Dialog.Close asChild>{button}</Dialog.Close> : button}
    </div>
  )
}
