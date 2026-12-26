/**
 * Fader slider, like a mixing desk: a sunken groove filled in purple up to the value,
 * a fader cap as the handle and optional tick marks below (styles in index.css,
 * `.dissonance-range`). Still a native range input, so keyboard, screen readers and
 * touch work as usual; this only paints the filled part of the groove and the ticks.
 */

import type { CSSProperties, InputHTMLAttributes } from 'react'

/** Handle width in px; keep in sync with `.dissonance-range` in index.css. */
const THUMB = 18

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, 'type' | 'value' | 'min' | 'max'> & {
  value: number
  min?: number
  max?: number
  /** Number of equal intervals marked below; every fifth mark (and both ends) is taller. */
  ticks?: number
}

export function RangeSlider({ value, min = 0, max = 100, ticks, className = '', style, disabled, ...rest }: Props) {
  const fraction = max > min ? Math.min(1, Math.max(0, (value - min) / (max - min))) : 0
  // The handle travels the groove minus its own width, so the fill ends under its centre.
  const fill = `calc(${THUMB / 2}px + (100% - ${THUMB}px) * ${fraction})`
  return (
    <div className={className}>
      <input
        type="range"
        min={min}
        max={max}
        value={value}
        disabled={disabled}
        className="dissonance-range w-full"
        style={{ ...style, '--fill': fill } as CSSProperties}
        {...rest}
      />
      {ticks !== undefined && (
        // Inset by half a handle on each side: the marks line up with the handle's centre.
        <div
          aria-hidden
          className={`flex justify-between -mt-1 ${disabled ? 'opacity-40' : ''}`}
          style={{ paddingInline: THUMB / 2 - 1 }}
        >
          {Array.from({ length: ticks + 1 }, (_, i) => (
            <span
              key={i}
              className={`w-0.5 rounded-full bg-border ${i % 5 === 0 || i === ticks ? 'h-2.5' : 'h-1.5'}`}
            />
          ))}
        </div>
      )}
    </div>
  )
}
