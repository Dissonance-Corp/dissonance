import { useEffect, useRef } from 'react'
import { createPortal } from 'react-dom'
import * as Avatar from '@radix-ui/react-avatar'
import { PersonImage } from '@/components/ui/PersonImage'
import { EyeOff, MonitorPlay } from 'lucide-react'
import type { Track } from 'livekit-client'
import { LiveThumbnail, LiveThumbnailPlaceholder } from '@/components/voice/LiveThumbnail'
import { useTranslation } from 'react-i18next'

const CARD_WIDTH = 276
// Roughly the card's height, to keep it inside the window.
const CARD_HEIGHT = 230

/** The pulsing red dot of "AO VIVO". */
export function LiveDot() {
  return (
    <span aria-hidden className="relative inline-flex size-2 shrink-0">
      <span className="absolute inset-0 animate-ping rounded-full bg-danger/70" />
      <span className="relative size-2 rounded-full bg-danger shadow-[0_0_8px_#F04747]" />
    </span>
  )
}

/** "AO VIVO" on frosted glass, for the top corner of a live picture. */
export function LiveGlassTag() {
  const { t } = useTranslation()
  return (
    <span data-fixed-dark className="inline-flex h-[22px] items-center gap-1.5 rounded-[7px] bg-bg-rail/60 px-2 text-[10px] font-black uppercase tracking-[0.08em] text-text-danger shadow-[inset_0_0_0_1px_rgba(255,255,255,.12)] backdrop-blur-md">
      <LiveDot />
      {t('sidebar.live')}
    </span>
  )
}

/**
 * Hovering someone who is live in the channel list ("Cinema"): the picture of their live
 * with a caption (who, and the game they share), and the button to watch it. While I already
 * watch it the real video plays and the button stops watching. A click on the picture watches
 * it, or (already watching, or my own) puts it on the stage.
 */
export function LiveHoverCard({
  channelId,
  userId,
  name,
  avatarUrl,
  subtitle,
  track,
  watching,
  isSelf,
  inCall,
  anchor,
  onWatch,
  onStopWatching,
  onFocus,
  onPointerEnter,
  onPointerLeave,
}: {
  channelId?: string
  userId: string
  name: string
  avatarUrl?: string | null
  /** Under the name: the game they share, or "Transmitindo agora". */
  subtitle: string
  /** The live's video, when I receive it (watching, or my own live). */
  track?: Track
  watching: boolean
  isSelf: boolean
  inCall: boolean
  anchor: { top: number; left: number }
  onWatch: () => void
  onStopWatching: () => void
  /** Put this live on the stage of the call (I already receive it). */
  onFocus: () => void
  onPointerEnter: () => void
  onPointerLeave: () => void
}) {
  const { t } = useTranslation()
  const videoRef = useRef<HTMLVideoElement>(null)

  useEffect(() => {
    const el = videoRef.current
    if (!el || !track) return
    track.attach(el)
    return () => {
      track.detach(el)
    }
  }, [track])

  const onPicture = isSelf || watching ? onFocus : onWatch

  const top = Math.min(Math.max(anchor.top, CARD_HEIGHT / 2 + 8), window.innerHeight - CARD_HEIGHT / 2 - 8)

  return createPortal(
    <div
      role="dialog"
      aria-label={t('watch.of', { name })}
      style={{ top, left: anchor.left, width: CARD_WIDTH }}
      className="fixed z-[100] -translate-y-1/2 overflow-hidden rounded-2xl bg-bg-rail text-text-primary shadow-[0_0_0_1px_#2B2D33,0_18px_44px_rgba(0,0,0,.6)]"
      onPointerEnter={onPointerEnter}
      onPointerLeave={onPointerLeave}
      data-floating-card
      data-testid="live-hover-card"
    >
      <div
        role="button"
        tabIndex={0}
        title={t('call.liveClickToFocus')}
        onClick={onPicture}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault()
            onPicture()
          }
        }}
        className="relative aspect-video cursor-pointer"
        data-testid="live-hover-picture"
      >
        {track ? (
          <video ref={videoRef} autoPlay playsInline muted className="absolute inset-0 h-full w-full bg-black object-contain" />
        ) : channelId ? (
          <LiveThumbnail channelId={channelId} userId={userId} className="absolute inset-0" />
        ) : (
          <LiveThumbnailPlaceholder />
        )}
        <span className="absolute left-2.5 top-2.5">
          <LiveGlassTag />
        </span>
        <span className="absolute inset-x-0 bottom-0 flex items-end gap-2.5 bg-gradient-to-b from-transparent to-[#08080A]/90 px-3 pb-2.5 pt-7">
          <Avatar.Root className="size-7 shrink-0 overflow-hidden rounded-lg bg-bg-surface">
            <PersonImage src={avatarUrl ?? undefined} alt="" className="h-full w-full object-cover" />
            <Avatar.Fallback className="flex h-full w-full items-center justify-center bg-brand text-[11px] font-extrabold text-white">
              {name[0]?.toUpperCase() ?? '?'}
            </Avatar.Fallback>
          </Avatar.Root>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[13.5px] font-black leading-tight">{name}</span>
            <span className="block truncate text-[11px] text-text-secondary">{subtitle}</span>
          </span>
        </span>
      </div>

      <div className="p-2.5">
        {isSelf ? (
          <p className="py-1.5 text-center text-xs font-bold text-text-secondary">{t('watch.yours')}</p>
        ) : watching ? (
          <button
            type="button"
            onClick={onStopWatching}
            className="flex h-[38px] w-full items-center justify-center gap-2 rounded-[11px] bg-bg-surface text-[13px] font-black text-text-normal transition-colors hover:bg-bg-active cursor-pointer"
          >
            <EyeOff size={16} /> {t('watch.stop')}
          </button>
        ) : (
          <>
            <button
              type="button"
              onClick={onWatch}
              className="flex h-[38px] w-full items-center justify-center gap-2 rounded-[11px] bg-brand text-[13px] font-black text-white shadow-[0_6px_18px_rgba(118,103,245,.35)] transition-colors hover:bg-brand-hover cursor-pointer"
            >
              <MonitorPlay size={16} /> {t('watch.start')}
            </button>
            {!inCall && <p className="mt-1.5 text-center text-[10.5px] text-text-muted">{t('watch.joinsCall')}</p>}
          </>
        )}
      </div>
    </div>,
    document.body
  )
}
