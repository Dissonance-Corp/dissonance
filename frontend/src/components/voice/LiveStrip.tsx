/**
 * The red strip on top of the voice panel while I'm live (sharing my screen): how long
 * it has been running, what is shared, its quality and sound, and an options icon that
 * opens the live menu (frame rate, optimise for, screen sound, switch source, stop).
 * The picture is always capped at 720p (`VIDEO_LIMITS`). Every option applies to the
 * running live without restarting it.
 */

import { useEffect, useState, type ReactElement, type ReactNode } from 'react'
import * as Popover from '@radix-ui/react-popover'
import { useTranslation } from 'react-i18next'
import { ArrowLeftRight, Settings2, Square, Trash2, Volume2, VolumeX } from 'lucide-react'
import { applyLiveSettings, clearMyLiveDrawings, setLiveAudio, switchLiveSource } from '@/hooks/useVoice'
import { drawFadeHint, drawFadeLabel, formatLiveTime, LIVE_FPS_OPTIONS, liveSurfaceLabel, type LiveSettings } from '@/lib/liveSettings'
import { DRAW_FADES } from '@/lib/drawStrokes'
import { VIDEO_LIMITS } from '@/lib/videoLimits'
import { useLiveStore } from '@/stores/liveStore'

/** Re-renders every second while `since` is set, for the elapsed time. */
function useNow(since: number | null) {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (since === null) return
    setNow(Date.now())
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [since])
  return now
}

export function LiveStrip({ onStop }: { onStop: () => void }) {
  const { t } = useTranslation()
  const live = useLiveStore()
  const now = useNow(live.startedAt)

  return (
    <div className="flex items-center gap-2.5 border-b border-danger/35 bg-danger/15 py-2.5 pl-3.5 pr-2">
      <span className="size-2.5 shrink-0 rounded-full bg-danger shadow-[0_0_0_4px_rgba(242,63,67,0.25)]" />
      <div className="min-w-0 flex-1">
        <p className="text-xs font-extrabold tracking-[0.08em] text-text-danger">
          {t('call.streaming')}{' '}
          {live.startedAt !== null && (
            <span className="font-bold tracking-normal tabular-nums text-text-primary">
              {formatLiveTime(now - live.startedAt)}
            </span>
          )}
        </p>
        <p className="mt-0.5 flex items-center gap-1.5 text-[11px] font-semibold text-text-secondary">
          <span className="truncate">
            {liveSurfaceLabel(live.surface)} · {VIDEO_LIMITS.shortSide}p · {live.fps}fps
          </span>
          <span className="text-border">·</span>
          {live.hasAudio && live.audioOn ? (
            <Volume2 size={13} className="shrink-0" role="img" aria-label={t('share.withSound')} />
          ) : (
            <VolumeX size={13} className="shrink-0 text-text-danger" role="img" aria-label={t('share.withoutSound')} />
          )}
        </p>
      </div>

      <LiveOptions
        onStop={onStop}
        trigger={(open) => (
          <button
            type="button"
            aria-label={t('share.options')}
            title={t('share.options')}
            className={`flex size-8 shrink-0 items-center justify-center transition-colors cursor-pointer ${
              open ? 'text-brand' : 'text-text-normal hover:text-white'
            }`}
          >
            <Settings2 size={18} />
          </button>
        )}
      />
    </div>
  )
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="px-2 py-1.5">
      <p className="mb-1.5 text-xs font-bold">{label}</p>
      {children}
    </div>
  )
}

function Segmented<T extends string | number>({
  value,
  options,
  onChange,
}: {
  value: T
  options: [T, string][]
  onChange: (value: T) => void
}) {
  return (
    <div
      role="radiogroup"
      className="grid gap-[3px] rounded-[9px] bg-bg-field p-[3px]"
      style={{ gridTemplateColumns: `repeat(${options.length}, minmax(0, 1fr))` }}
    >
      {options.map(([option, label]) => (
        <button
          key={String(option)}
          type="button"
          role="radio"
          aria-checked={value === option}
          onClick={() => onChange(option)}
          className={`h-[26px] rounded-[7px] text-[11px] font-bold transition-colors cursor-pointer ${
            value === option ? 'bg-brand text-white' : 'text-text-secondary hover:text-text-primary'
          }`}
        >
          {label}
        </button>
      ))}
    </div>
  )
}

/**
 * The live's menu (frame rate, optimise for, screen sound, switch source, stop),
 * opened by `trigger`: the options icon of the strip, or the live key over the picture.
 */
export function LiveOptions({
  trigger,
  onStop,
  align = 'end',
  sideOffset = 14,
}: {
  trigger: (open: boolean) => ReactElement
  onStop: () => void
  align?: 'start' | 'center' | 'end'
  sideOffset?: number
}) {
  const { t } = useTranslation()
  const live = useLiveStore()
  const [open, setOpen] = useState(false)

  function change(patch: Partial<LiveSettings>) {
    live.updateSettings(patch)
    void applyLiveSettings()
  }

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>{trigger(open)}</Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          side="top"
          align={align}
          sideOffset={sideOffset}
          collisionPadding={12}
          aria-label={t('share.options')}
          className="z-[55] flex w-[268px] flex-col gap-0.5 rounded-[14px] border border-border bg-bg-rail p-1.5 text-text-primary shadow-[0_12px_32px_rgba(0,0,0,0.55)] outline-none"
        >
          <p className="mx-2 mb-1 mt-1.5 text-[10px] font-extrabold tracking-[0.1em] text-text-muted">{t('share.stream').toUpperCase()}</p>

          <Field label={t('share.fps')}>
            <Segmented
              value={live.fps}
              options={LIVE_FPS_OPTIONS.map((f) => [f, `${f} fps`])}
              onChange={(fps) => change({ fps })}
            />
          </Field>
          <Field label={t('share.optimiseFor')}>
            <Segmented
              value={live.hint}
              options={[
                ['motion', t('share.motion')],
                ['detail', t('share.detail')],
              ]}
              onChange={(hint) => change({ hint })}
            />
            <p className="mt-1.5 text-[10px] text-text-muted">
              {t(live.hint === 'motion' ? 'live.motionHint' : 'live.detailHint')}
            </p>
          </Field>

          {live.hasAudio && (
            <button
              type="button"
              role="switch"
              aria-checked={live.audioOn}
              onClick={() => void setLiveAudio(!live.audioOn)}
              className="flex items-center gap-2.5 rounded-[9px] p-2 text-left transition-colors cursor-pointer hover:bg-white/5"
            >
              <Volume2 size={16} className="shrink-0 text-text-secondary" />
              <span className="flex-1 text-xs font-bold">{t('share.screenSound')}</span>
              <span
                className={`relative h-[18px] w-[30px] shrink-0 rounded-full transition-colors ${
                  live.audioOn ? 'bg-success' : 'bg-border'
                }`}
              >
                <span
                  className={`absolute top-0.5 size-3.5 rounded-full bg-white transition-[left] ${
                    live.audioOn ? 'left-[14px]' : 'left-0.5'
                  }`}
                />
              </span>
            </button>
          )}

          <button
            type="button"
            onClick={() => {
              setOpen(false)
              void switchLiveSource()
            }}
            className="flex items-center gap-2.5 rounded-[9px] p-2 text-left transition-colors cursor-pointer hover:bg-white/5"
          >
            <ArrowLeftRight size={16} className="shrink-0 text-text-secondary" />
            <span className="flex-1 text-xs font-bold">{t('share.switch')}</span>
          </button>

          <div className="mx-1.5 my-1 h-px bg-bg-surface" />
          {/* Who may draw on this live, and clearing what's on it */}
          <p className="mx-2 mb-1 mt-1 text-[10px] font-extrabold tracking-[0.1em] text-text-muted">{t('live.draw.section').toUpperCase()}</p>
          <Field label={t('live.draw.who')}>
            <Segmented
              value={live.liveDrawPolicy}
              options={[
                ['all', t('live.draw.all')],
                ['laser', t('live.draw.laser')],
                ['off', t('live.draw.off')],
              ]}
              onChange={(policy) => live.setLiveDrawPolicy(policy)}
            />
            <p className="mt-1.5 text-[10px] text-text-muted">{t(`live.draw.${live.liveDrawPolicy}Hint`)}</p>
          </Field>
          {/* Only the pen leaves ink that stays: with "laser only" or "nobody" there is nothing to time */}
          {live.liveDrawPolicy === 'all' && (
            <Field label={t('live.draw.fade')}>
              <Segmented
                value={live.liveDrawFade}
                options={DRAW_FADES.map((f) => [f, drawFadeLabel(f)])}
                onChange={(fade) => live.setLiveDrawFade(fade)}
              />
              <p className="mt-1.5 text-[10px] text-text-muted">{drawFadeHint(live.liveDrawFade)}</p>
            </Field>
          )}
          <button
            type="button"
            onClick={() => {
              setOpen(false)
              clearMyLiveDrawings()
            }}
            className="flex items-center gap-2.5 rounded-[9px] p-2 text-left text-text-danger transition-colors cursor-pointer hover:bg-white/5"
          >
            <Trash2 size={16} className="shrink-0" />
            <span className="flex-1 text-xs font-bold">{t('draw.clear')}</span>
          </button>

          <div className="mx-1.5 my-1 h-px bg-bg-surface" />
          <button
            type="button"
            onClick={() => {
              setOpen(false)
              onStop()
            }}
            className="flex items-center gap-2.5 rounded-[9px] bg-danger/12 p-2 text-left text-text-danger transition-colors cursor-pointer hover:bg-danger/20"
          >
            <Square size={14} fill="currentColor" className="shrink-0" />
            <span className="flex-1 text-xs font-bold">{t('share.stop')}</span>
          </button>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}
