/**
 * Volume slider: the whole pill is the control (purple fills up to the value), with
 * the speaker icon and the value inside. The icon mutes (value 0) and, clicked
 * again, brings back the volume from before. Still a native range input underneath,
 * so keyboard and screen readers work as usual. Styles: `.dissonance-pill` in index.css.
 */

import { useRef } from 'react'
import { Mic, MicOff, MonitorOff, MonitorPlay, Volume1, Volume2, VolumeX } from 'lucide-react'

/** How far the fill must reach before the icon / the value sit on purple (and turn white). */
const ICON_EDGE = 0.14
const VALUE_EDGE = 0.86

export function VolumeSlider({
  value,
  min = 0,
  max = 100,
  onValueChange,
  label,
  kind = 'speaker',
  className = '',
}: {
  value: number
  min?: number
  max?: number
  onValueChange: (value: number) => void
  /** Accessible name of the slider, e.g. "Volume do soundboard". */
  label: string
  /**
   * The icon: a speaker that follows the level, a microphone for someone's voice, or a screen
   * for the sound of their live, so the two pills side by side in a person's menu don't look alike.
   */
  kind?: 'speaker' | 'voice' | 'stream'
  className?: string
}) {
  // The volume before muting, to bring it back on unmute.
  const beforeMute = useRef<number | null>(null)
  const fraction = max > min ? Math.min(1, Math.max(0, (value - min) / (max - min))) : 0
  const muted = value <= 0
  // Muting means 0: a slider that can't reach it (a sound's own volume) has a plain icon.
  const canMute = min <= 0

  function toggleMute() {
    if (muted) {
      onValueChange(beforeMute.current ?? Math.min(100, max))
      beforeMute.current = null
    } else {
      beforeMute.current = value
      onValueChange(0)
    }
  }

  const Icon =
    kind === 'voice' ? (muted ? MicOff : Mic) : kind === 'stream' ? (muted ? MonitorOff : MonitorPlay) : muted ? VolumeX : fraction < 0.5 ? Volume1 : Volume2
  // On the purple fill: white inline, as the light theme remaps the `text-white` class.
  const onFill = (edge: number) => (fraction > edge ? { color: '#FFFFFF' } : undefined)

  return (
    <div className={`dissonance-pill relative h-8 overflow-hidden rounded-xl bg-border ${className}`}>
      <div className="absolute inset-y-0 left-0 bg-brand" style={{ width: `${fraction * 100}%` }} />
      <input
        type="range"
        min={min}
        max={max}
        value={value}
        onChange={(e) => {
          beforeMute.current = null
          onValueChange(Number(e.target.value))
        }}
        aria-label={label}
        className="absolute inset-0 h-full w-full"
      />
      {canMute ? (
        <button
          type="button"
          onClick={toggleMute}
          aria-label={muted ? `Desmutar: ${label}` : `Mutar: ${label}`}
          aria-pressed={muted}
          title={muted ? 'Desmutar' : 'Mutar'}
          style={onFill(ICON_EDGE)}
          className="absolute inset-y-1 left-1 z-10 flex w-7 items-center justify-center rounded-lg text-text-secondary transition-colors cursor-pointer hover:bg-black/15"
        >
          <Icon size={16} />
        </button>
      ) : (
        <Icon
          size={16}
          aria-hidden
          style={onFill(ICON_EDGE)}
          className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-text-secondary"
        />
      )}
      <span
        style={onFill(VALUE_EDGE)}
        className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-xs font-bold tabular-nums text-text-secondary"
      >
        {value}%
      </span>
    </div>
  )
}
