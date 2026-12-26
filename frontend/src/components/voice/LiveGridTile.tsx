import { useState } from 'react'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { MonitorPlay } from 'lucide-react'
import { LiveThumbnail } from '@/components/voice/LiveThumbnail'
import { LiveGlassTag } from '@/components/voice/LiveHoverCard'
import { GRID_TILE_SHAPE } from '@/components/voice/ParticipantTile'
import { useTranslation } from 'react-i18next'

/**
 * Someone's live in the room grid ("Cinema"): never the live itself, only its still picture,
 * with "Assistir live" on frosted glass and a caption (who, and the game they share). Watching
 * puts the live on the big stage.
 */
export function LiveGridTile({
  channelId,
  userId,
  name,
  avatarUrl,
  subtitle,
  onWatch,
}: {
  channelId: string
  userId: string
  name: string
  avatarUrl?: string | null
  subtitle: string
  onWatch: () => void
}) {
  const { t } = useTranslation()
  const [hasPicture, setHasPicture] = useState(false)
  return (
    // A container: with many people in the room the tile is small, and the button and the
    // "just started" line shrink with it (sized by the tile, not by the window).
    <div
      className={`@container relative ${GRID_TILE_SHAPE} w-full overflow-hidden rounded-2xl bg-bg-rail shadow-[inset_0_0_0_1px_rgba(255,255,255,.08)] select-none`}
      onDoubleClick={onWatch}
      data-testid="live-tile"
    >
      <LiveThumbnail channelId={channelId} userId={userId} dim quiet onPictureChange={setHasPicture} className="absolute inset-0" />
      <span className="absolute left-2.5 top-2.5">
        <LiveGlassTag />
      </span>
      {/* The button sits right in the middle of the picture; the "just started" line hangs below it. */}
      <span className="pointer-events-none absolute inset-0 flex items-center justify-center">
        <button
          type="button"
          onClick={onWatch}
          className="pointer-events-auto flex h-7 items-center gap-1.5 rounded-[9px] bg-white/15 px-2.5 text-[11px] font-black text-white shadow-[inset_0_0_0_1px_rgba(255,255,255,.28),0_8px_24px_rgba(0,0,0,.45)] backdrop-blur-md transition-colors hover:bg-white/25 cursor-pointer @min-[16rem]:h-8 @min-[16rem]:px-3 @min-[16rem]:text-xs @min-[22rem]:h-10 @min-[22rem]:gap-2 @min-[22rem]:rounded-xl @min-[22rem]:px-[18px] @min-[22rem]:text-[13px]"
          aria-label={t('sidebar.watchLive', { name })}
        >
          <MonitorPlay className="size-3.5 @min-[22rem]:size-4" /> {t('watch.start')}
        </button>
      </span>
      {!hasPicture && (
        <span className="absolute inset-x-2 top-1/2 mt-5 hidden truncate text-center text-[10.5px] text-text-secondary @min-[18rem]:block @min-[22rem]:mt-7 @min-[22rem]:text-[11px]">
          {t('watch.justStarted')}
          <span className="hidden @min-[22rem]:inline"> · {t('watch.previewSoon')}</span>
        </span>
      )}
      <span className="absolute inset-x-0 bottom-0 flex items-end gap-2 bg-gradient-to-b from-transparent to-[#08080A]/90 px-3 pb-2.5 pt-6">
        <Avatar.Root className="size-6 shrink-0 overflow-hidden rounded-[7px] bg-bg-surface">
          <PersonImage src={avatarUrl ?? undefined} alt="" className="h-full w-full object-cover" />
          <Avatar.Fallback className="flex h-full w-full items-center justify-center bg-brand text-[10px] font-extrabold text-white">
            {name[0]?.toUpperCase() ?? '?'}
          </Avatar.Fallback>
        </Avatar.Root>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[12.5px] font-black leading-tight text-text-primary">{name}</span>
          <span className="block truncate text-[11px] text-text-secondary">{subtitle}</span>
        </span>
      </span>
    </div>
  )
}
