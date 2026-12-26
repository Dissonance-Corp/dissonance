import * as DropdownMenu from '@radix-ui/react-dropdown-menu'
import { Cast, EllipsisVertical, EyeOff, LayoutGrid, Loader2, Maximize2, Minimize2, PencilLine, Scaling, Users } from 'lucide-react'
import type { ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { VolumeSlider } from '@/components/ui/VolumeSlider'

/**
 * The top-right keys of the phone call screen while something is big on it (a live or a camera):
 * only what is used while watching stays out (cast to the TV, fullscreen), the rest goes in
 * "More options". Eight small keys in a row did not fit a phone: the channel name disappeared
 * and "Stop watching" showed twice (here and in the bottom bar).
 */
export interface PhoneStageControlsProps {
  /** Cast to a TV, when this phone can and there is someone else's live (or one on the TV). */
  cast: { casting: boolean; busy: boolean; onToggle: () => void } | null
  fullscreen: boolean
  onToggleFullscreen: () => void
  /** Back to everyone in a grid; `live` says whether a live (or a camera) is the big picture. */
  onGrid: () => void
  live: boolean
  /** The live's own sound, for someone watching another person's live. */
  streamVolume: { value: number; onChange: (value: number) => void } | null
  fitMode: 'contain' | 'cover'
  onToggleFit: () => void
  /** Drawing over the live, when its owner allows it. */
  draw: { on: boolean; onToggle: () => void } | null
  onMembers: () => void
  /** Stop receiving someone else's live. */
  onStopWatching: (() => void) | null
}

const KEY =
  'flex size-9 shrink-0 items-center justify-center rounded-full bg-black/45 text-white backdrop-blur-sm transition-colors cursor-pointer active:bg-white/25 disabled:opacity-50 data-[state=open]:bg-white/25'

export function PhoneStageControls({
  cast,
  fullscreen,
  onToggleFullscreen,
  onGrid,
  live,
  streamVolume,
  fitMode,
  onToggleFit,
  draw,
  onMembers,
  onStopWatching,
}: PhoneStageControlsProps) {
  const { t } = useTranslation()
  return (
    <div className="flex items-center gap-2" data-testid="phone-stage-controls">
      {cast && (
        <button
          type="button"
          onClick={cast.onToggle}
          disabled={cast.busy}
          aria-pressed={cast.casting}
          aria-label={t(cast.casting ? 'screenCast.stop' : 'screenCast.start')}
          title={t(cast.casting ? 'screenCast.stop' : 'screenCast.start')}
          className={`${KEY} ${cast.casting ? 'bg-brand!' : ''}`}
          data-testid="screen-cast"
        >
          {cast.busy ? <Loader2 size={18} className="animate-spin" /> : <Cast size={18} />}
        </button>
      )}
      <button
        type="button"
        onClick={onToggleFullscreen}
        aria-label={t(fullscreen ? 'call.exitFullscreen' : 'call.fullscreen')}
        title={t(fullscreen ? 'call.exitFullscreen' : 'call.fullscreen')}
        className={KEY}
      >
        {fullscreen ? <Minimize2 size={18} /> : <Maximize2 size={18} />}
      </button>
      <DropdownMenu.Root modal={false}>
        <DropdownMenu.Trigger asChild>
          <button type="button" aria-label={t('common.moreOptions')} title={t('common.moreOptions')} className={KEY}>
            <EllipsisVertical size={18} />
          </button>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="end"
            sideOffset={6}
            collisionPadding={12}
            className="z-50 w-64 max-w-[calc(100vw-24px)] rounded-xl border border-border bg-bg-surface p-1.5 text-sm font-semibold shadow-2xl"
            data-testid="phone-stage-menu"
          >
            {streamVolume && (
              <div
                className="px-3 pb-2.5 pt-2"
                // The slider takes the arrow keys and the drag, not the menu.
                onKeyDown={(e) => e.stopPropagation()}
                onPointerDown={(e) => e.stopPropagation()}
              >
                <p className="mb-1.5 text-xs font-bold text-text-muted">{t('call.streamSound')}</p>
                <VolumeSlider value={streamVolume.value} onValueChange={streamVolume.onChange} label={t('call.streamSound')} kind="stream" />
              </div>
            )}
            <Item icon={<LayoutGrid size={18} />} label={t(live ? 'call.gridAllShort' : 'call.leaveFocusShort')} onSelect={onGrid} />
            <Item
              icon={<Scaling size={18} />}
              label={t(fitMode === 'contain' ? 'call.fill' : 'call.fit')}
              onSelect={onToggleFit}
            />
            {draw && (
              <Item icon={<PencilLine size={18} />} label={t('call.draw')} onSelect={draw.onToggle} checked={draw.on} />
            )}
            <Item icon={<Users size={18} />} label={t('serverSettings.tabs.members')} onSelect={onMembers} />
            {onStopWatching && (
              <>
                <DropdownMenu.Separator className="mx-1.5 my-1 h-px bg-border" />
                <Item icon={<EyeOff size={18} />} label={t('watch.stop')} onSelect={onStopWatching} danger />
              </>
            )}
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>
  )
}

function Item({
  icon,
  label,
  onSelect,
  danger = false,
  checked,
}: {
  icon: ReactNode
  label: string
  onSelect: () => void
  danger?: boolean
  /** A switch (drawing): shown as on. */
  checked?: boolean
}) {
  return (
    <DropdownMenu.Item
      onSelect={onSelect}
      aria-checked={checked}
      className={`flex min-h-11 cursor-pointer items-center gap-3 rounded-lg px-3 outline-none transition-colors ${
        danger
          ? 'text-text-danger data-highlighted:bg-danger data-highlighted:text-white'
          : checked
            ? 'bg-brand/20 text-text-primary data-highlighted:bg-brand data-highlighted:text-white'
            : 'text-text-normal data-highlighted:bg-brand data-highlighted:text-white'
      }`}
    >
      {icon}
      <span className="truncate">{label}</span>
    </DropdownMenu.Item>
  )
}
