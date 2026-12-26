/**
 * Chip on a voice room in the channel list: how long it has had people, then how many
 * are in it ("12 min | 2"). Without a known start time it shows only the count.
 */

import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { formatRoomTime } from '@/lib/roomTime'

/** Refresh often enough for a minute-resolution label to change on time. */
const TICK_MS = 30_000

export function VoiceRoomChip({ since, count }: { since: number | null; count: number }) {
  const { t } = useTranslation()
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (since === null) return
    const timer = setInterval(() => setNow(Date.now()), TICK_MS)
    return () => clearInterval(timer)
  }, [since])

  const people = t('call.roomPeople', { count })
  const open = since === null ? null : now / 1000 - since
  const time = open === null ? null : formatRoomTime(open)
  return (
    <span
      title={open !== null && time ? t('call.roomOpenFor', { people, time: open < 60 ? t('game.lessThanMinute') : time }) : people}
      className="ml-1 flex h-5 shrink-0 items-center overflow-hidden rounded-[5px] border border-bg-surface text-[11px] font-bold"
    >
      {time && <span className="px-1.5 tabular-nums text-text-muted">{time}</span>}
      <span className={`px-1.5 tabular-nums text-text-primary ${time ? 'flex h-full items-center border-l border-bg-surface' : ''}`}>
        {count}
      </span>
    </span>
  )
}
