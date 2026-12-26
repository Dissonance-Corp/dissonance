/**
 * Presence mark on a profile photo: a small square with rounded corners (the shape of
 * the app's photos and keys, not Discord's dot), in the status colour, cut out from the
 * background by a border of the surface colour. Sits on the photo's bottom-right corner;
 * the photo's wrapper must be `relative`.
 *
 * A small phone in the same colour replaces the square when the person is on their phone
 * or tablet: pass `userId` to read it from presence, or `mobile` to say so directly.
 */

import { useUserIsMobile } from '@/stores/presenceStore'

const SIZES = {
  sm: 'size-3 rounded-[4px] border-2 -right-0.5 -bottom-0.5',
  md: 'size-3.5 rounded-[5px] border-[3px] -right-1 -bottom-1',
  lg: 'size-5 rounded-[7px] border-[3px] -right-1 -bottom-1',
  xl: 'size-6 rounded-[8px] border-[5px] -right-1 -bottom-1',
} as const

const PHONE_SIZES = {
  sm: 'w-3 h-4 rounded-[4px] -right-1 -bottom-1 p-px',
  md: 'w-3.5 h-[18px] rounded-[5px] -right-1 -bottom-1.5 p-0.5',
  lg: 'w-5 h-6 rounded-[7px] -right-1.5 -bottom-1.5 p-0.5',
  xl: 'w-6 h-8 rounded-[8px] -right-1.5 -bottom-1.5 p-1',
} as const

export function StatusBadge({
  color,
  surface,
  size = 'md',
  label,
  mobile,
  userId,
}: {
  /** Status colour (getStatusColor). */
  color: string
  /** Colour of what is behind the photo, used for the cut-out border. */
  surface: string
  size?: keyof typeof SIZES
  /** Accessible name, e.g. "Status: Ausente"; omit when the status is written next to it. */
  label?: string
  /** On a phone or tablet: shows a phone instead of the square. Wins over `userId`. */
  mobile?: boolean
  /** Whose photo this is; the phone shows when presence says they are on a phone or tablet. */
  userId?: string | null
}) {
  const fromPresence = useUserIsMobile(userId)
  if (mobile ?? fromPresence) {
    return (
      <span
        data-mobile="true"
        className={`absolute ${PHONE_SIZES[size]}`}
        style={{ background: surface }}
        role={label ? 'img' : undefined}
        aria-label={label}
        aria-hidden={label ? undefined : true}
      >
        <svg viewBox="0 0 10 16" className="block size-full" fill="none" aria-hidden="true">
          <rect x="1.25" y="1.25" width="7.5" height="13.5" rx="2.2" stroke={color} strokeWidth="2.5" />
          <rect x="3.6" y="11.2" width="2.8" height="1.6" rx="0.8" fill={color} />
        </svg>
      </span>
    )
  }

  return (
    <span
      className={`absolute ${SIZES[size]}`}
      style={{ background: color, borderColor: surface }}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    />
  )
}
