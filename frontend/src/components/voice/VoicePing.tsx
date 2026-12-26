import { useEffect, useState } from 'react'
import type { Room } from 'livekit-client'
import { PING_COLORS, classifyPing, formatPing, type PingQuality } from '@/lib/ping'

/** Refresh rate of the ping: the SDK measures it every few seconds anyway. */
const REFRESH_MS = 2000

/** Lit signal bars (out of 4) by quality, like a phone's signal. */
const LIT_BARS: Record<PingQuality, number> = { unknown: 0, poor: 1, fair: 2, good: 3 }
const BAR_HEIGHTS = [4, 6.5, 9, 12]

/** The current signalling round-trip time: signal bars coloured by quality, then the number. */
export function VoicePing({ room }: { room: Room | null }) {
  const [ping, setPing] = useState<number | null>(null)

  useEffect(() => {
    if (!room) {
      setPing(null)
      return
    }
    const read = () => setPing(room.engine?.client?.rtt ?? null)
    read()
    const timer = setInterval(read, REFRESH_MS)
    return () => clearInterval(timer)
  }, [room])

  const quality = classifyPing(ping)
  return (
    <span
      title="Ping"
      data-quality={quality}
      className="ml-1 flex shrink-0 items-center gap-1 text-xs font-semibold leading-none tabular-nums text-text-secondary"
    >
      <svg width="16" height="12" viewBox="0 0 16 12" aria-hidden="true">
        {BAR_HEIGHTS.map((h, i) => (
          <rect
            key={i}
            x={i * 4.3}
            y={12 - h}
            width="3"
            height={h}
            rx="1"
            style={{ fill: i < LIT_BARS[quality] ? PING_COLORS[quality] : 'var(--color-border)' }}
          />
        ))}
      </svg>
      {formatPing(ping)}
    </span>
  )
}
