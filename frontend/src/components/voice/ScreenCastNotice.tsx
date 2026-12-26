import { Cast } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { GRID_TILE_SHAPE } from '@/components/voice/ParticipantTile'

/**
 * Where a live's picture would be while a TV is playing it: this browser is not receiving the live
 * (it would only spend the data twice), and says where it went and how to get it back.
 */
export function ScreenCastNotice({
  deviceName,
  onStop,
  compact = false,
}: {
  deviceName: string | null
  onStop: () => void
  /** A tile in the room grid instead of the whole stage. */
  compact?: boolean
}) {
  const { t } = useTranslation()
  return (
    <div
      className={`flex w-full flex-col items-center justify-center bg-bg-rail text-center ${
        compact
          ? // A grid tile: as big as the others, so small on a phone (two per row).
            `${GRID_TILE_SHAPE} gap-2 rounded-2xl px-3`
          : 'h-full min-h-0 flex-1 gap-3 rounded-2xl border border-line px-6'
      }`}
      role="status"
      data-testid="screen-cast-notice"
    >
      <Cast className={`${compact ? 'size-6' : 'size-8'} shrink-0 text-brand`} aria-hidden="true" />
      <p className={`max-w-md font-semibold text-text-primary ${compact ? 'line-clamp-4 text-xs' : 'text-sm'}`}>
        {t('screenCast.casting', { device: deviceName ?? t('screenCast.deviceFallback') })}
      </p>
      <button
        type="button"
        onClick={onStop}
        className="flex h-8 shrink-0 items-center gap-1.5 rounded-[10px] bg-bg-surface px-3 text-xs font-extrabold text-text-normal transition-colors hover:bg-bg-active hover:text-white cursor-pointer"
        data-testid="screen-cast-stop"
      >
        {t('screenCast.stop')}
      </button>
    </div>
  )
}
