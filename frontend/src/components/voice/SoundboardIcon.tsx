/**
 * The soundboard icon: a slice of a real voice track (irregular audio bars). Still at
 * rest; it beats while `active`, and when it stops each bar eases from wherever it
 * was back to rest instead of jumping.
 */

import { useEffect, useRef } from 'react'

/** Resting height (fraction of the full bar) and animation offset, by bar from left to right. */
const BARS = [
  { x: 14.4, rest: 0.3, delay: -0.2 },
  { x: 28.1, rest: 0.85, delay: -0.6 },
  { x: 41.8, rest: 0.5, delay: -1 },
  { x: 55.5, rest: 1, delay: -1.4 },
  { x: 69.2, rest: 0.4, delay: -1.8 },
  { x: 82.9, rest: 0.7, delay: -2.2 },
  { x: 96.6, rest: 0.2, delay: -2.6 },
]

const SETTLE = 'transform 0.7s cubic-bezier(0.22, 1, 0.36, 1)'

/** The bar's current vertical scale, mid-animation included. */
function currentScale(el: SVGRectElement) {
  const transform = getComputedStyle(el).transform
  if (!transform || transform === 'none' || typeof DOMMatrixReadOnly === 'undefined') return null
  return new DOMMatrixReadOnly(transform).d
}

export function SoundboardIcon({ size = 20, active = false }: { size?: number; active?: boolean }) {
  const bars = useRef<(SVGRectElement | null)[]>([])
  const wasActive = useRef(false)

  useEffect(() => {
    const els = bars.current
    if (active) {
      els.forEach((el) => el?.classList.add('soundboard-beat-on'))
    } else if (wasActive.current) {
      // Freeze each bar where the animation left it, then glide to rest.
      const scales = els.map((el) => (el ? currentScale(el) : null))
      els.forEach((el, i) => {
        if (!el) return
        el.classList.remove('soundboard-beat-on')
        el.style.transition = 'none'
        el.style.transform = `scaleY(${scales[i] ?? BARS[i].rest})`
      })
      els[0]?.getBoundingClientRect() // apply the frozen state before transitioning
      els.forEach((el, i) => {
        if (!el) return
        el.style.transition = SETTLE
        el.style.transform = `scaleY(${BARS[i].rest})`
      })
    }
    wasActive.current = active
  }, [active])

  return (
    <svg width={size} height={size} viewBox="0 0 120 120" fill="currentColor" aria-hidden="true">
      {BARS.map((bar, i) => (
        <rect
          key={bar.x}
          ref={(el) => {
            bars.current[i] = el
          }}
          className="soundboard-beat"
          x={bar.x}
          y={14}
          width={9}
          height={92}
          rx={4.5}
          style={{ transform: `scaleY(${bar.rest})`, animationDelay: `${bar.delay}s` }}
        />
      ))}
    </svg>
  )
}
