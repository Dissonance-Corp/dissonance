import { useEffect, useState } from 'react'
import logo from '@/images/logo_vetorizada.png'
import { liveThumbnailUrl, thumbnailVersion, THUMBNAIL_INTERVAL_MS } from '@/lib/liveThumbnails'
import { useTranslation } from 'react-i18next'

/**
 * The still picture of someone's live (a new one every 30 seconds), filling its box. Until the
 * first picture exists (the live just started) it shows the Dissonance placeholder instead.
 */
export function LiveThumbnail({
  channelId,
  userId,
  className = '',
  dim = false,
  quiet = false,
  onPictureChange,
}: {
  channelId: string
  userId: string
  /** Positioning of the box (default: relative). */
  className?: string
  /** Darker picture, for a button drawn over it. */
  dim?: boolean
  /** Placeholder without the mark and the words (the caller says it elsewhere). */
  quiet?: boolean
  /** Told whether a picture is on screen (false = the placeholder). */
  onPictureChange?: (hasPicture: boolean) => void
}) {
  const [version, setVersion] = useState(() => thumbnailVersion())
  // The picture on screen; the next one loads hidden and replaces it only once it arrived,
  // so it never blinks (and a missing one keeps the last, or the placeholder).
  const [shown, setShown] = useState<string | null>(null)

  useEffect(() => {
    const timer = setInterval(() => setVersion(thumbnailVersion()), THUMBNAIL_INTERVAL_MS / 3)
    return () => clearInterval(timer)
  }, [])

  const hasPicture = shown !== null
  useEffect(() => {
    onPictureChange?.(hasPicture)
  }, [hasPicture, onPictureChange])

  const next = liveThumbnailUrl(channelId, userId, version)

  return (
    <div className={`overflow-hidden bg-bg-rail ${className || 'relative'}`} data-testid="live-thumbnail">
      {shown ? (
        <img
          src={shown}
          alt=""
          draggable={false}
          className={`absolute inset-0 h-full w-full object-cover ${dim ? 'brightness-[.7]' : ''}`}
        />
      ) : (
        <LiveThumbnailPlaceholder quiet={quiet} />
      )}
      {next !== shown && <img src={next} alt="" aria-hidden className="hidden" onLoad={() => setShown(next)} />}
    </div>
  )
}

/**
 * "The live just started": the Dissonance colours, with the mark and a line above the caption
 * that cards draw at the bottom (`quiet`: the colours alone).
 */
export function LiveThumbnailPlaceholder({ quiet = false }: { quiet?: boolean }) {
  const { t } = useTranslation()
  return (
    <div
      className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 px-3 pt-7 pb-12 text-center"
      style={{
        background:
          'radial-gradient(120% 120% at 20% 0%, rgba(118,103,245,.4), transparent 60%), radial-gradient(90% 90% at 100% 100%, rgba(53,201,138,.2), transparent 60%), #141518',
      }}
      data-testid="live-thumbnail-placeholder"
      data-fixed-dark
    >
      {!quiet && (
        <>
          <img src={logo} alt="" className="size-9 rounded-xl shadow-[0_8px_24px_rgba(0,0,0,.5)]" />
          <span className="text-[11.5px] font-bold text-text-normal">{t('watch.justStarted')}</span>
        </>
      )}
    </div>
  )
}
