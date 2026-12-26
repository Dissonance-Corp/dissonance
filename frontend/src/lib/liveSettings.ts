import i18n from '@/i18n'
import { VIDEO_LIMITS } from '@/lib/videoLimits'
import { isDrawFade, isDrawPolicy, type DrawFade, type DrawPolicy } from '@/lib/drawStrokes'

/**
 * Live (screen share) options from the strip's menu: quality, frame rate and what to
 * optimise for. They are applied to the capture while the live runs, so changing them
 * never restarts the broadcast.
 */

export type LiveFps = 15 | 30
/** `motion`: smoother (games, video). `detail`: sharper (code, documents). */
export type LiveHint = 'motion' | 'detail'

export interface LiveSettings {
  fps: LiveFps
  hint: LiveHint
  /** Who may draw on my lives, from the start of each one (Settings › Voice & video). */
  drawPolicy: DrawPolicy
  /** How long pen strokes stay on my lives (seconds; 0 = until erased), from the start of each one. */
  drawFade: DrawFade
  /** Desktop app: show what viewers draw over the screen I share. */
  drawOverlay: boolean
}

/** Frame rates the menu offers: never above the call's limit (`VIDEO_LIMITS`). */
export const LIVE_FPS_OPTIONS: readonly LiveFps[] = [15, 30]

/**
 * 30 fps by default, optimised for motion. Every live is capped at 720p/30 fps (see
 * `videoLimits.ts`): with the same bits, a game in motion looks cleaner on fewer pixels.
 */
export const DEFAULT_LIVE_SETTINGS: LiveSettings = { fps: VIDEO_LIMITS.frameRate, hint: 'motion', drawPolicy: 'all', drawFade: 0, drawOverlay: true }

/**
 * Settings saved by an older version could hold what is no longer allowed (60 fps, a
 * quality other than 720p): anything outside the limits falls back to the default.
 */
export function sanitizeLiveSettings(raw: unknown): LiveSettings {
  const saved = (raw && typeof raw === 'object' ? raw : {}) as Partial<Record<keyof LiveSettings, unknown>>
  return {
    fps: LIVE_FPS_OPTIONS.find((f) => f === saved.fps) ?? DEFAULT_LIVE_SETTINGS.fps,
    hint: saved.hint === 'detail' || saved.hint === 'motion' ? saved.hint : DEFAULT_LIVE_SETTINGS.hint,
    drawPolicy: isDrawPolicy(saved.drawPolicy) ? saved.drawPolicy : DEFAULT_LIVE_SETTINGS.drawPolicy,
    drawFade: isDrawFade(saved.drawFade) ? saved.drawFade : DEFAULT_LIVE_SETTINGS.drawFade,
    drawOverlay: saved.drawOverlay !== false,
  }
}

/** Bits per second for the top layer at 30 fps (720p). */
const BITRATE_AT_30 = 5_000_000

/**
 * Encoder ceiling (top layer) for the chosen frame rate. It is a ceiling, not a target: on a
 * weaker upload the browser measures the link and sends less.
 */
export function liveMaxBitrate({ fps }: Pick<LiveSettings, 'fps'>): number {
  return Math.round(BITRATE_AT_30 * (fps <= 15 ? 0.6 : 1))
}

/**
 * Encoding for the published screen track. The capture constraints below decide the real size
 * and rate; this lifts LiveKit's default screen preset (15 fps, 2.5 Mbps) up to the limit
 * and sets the bitrate ceiling above. Never more than `VIDEO_LIMITS.frameRate`.
 */
export function liveEncoding(settings: Pick<LiveSettings, 'fps'>) {
  return { maxBitrate: liveMaxBitrate(settings), maxFramerate: Math.min(settings.fps, VIDEO_LIMITS.frameRate) }
}

/**
 * What the encoder gives up when the computer or the connection can't keep up. LiveKit's
 * default for a screen share keeps the resolution and drops frames, which turned a game live
 * into choppy movement. "Motion" keeps the frames and lowers sharpness instead; "detail"
 * (code, documents) keeps it sharp.
 */
export function liveDegradationPreference(hint: LiveHint): RTCDegradationPreference {
  return hint === 'motion' ? 'maintain-framerate' : 'maintain-resolution'
}

/** The browser's hint for the capture: how the encoder should treat the picture. */
export function liveContentHint(hint: LiveHint): 'motion' | 'detail' {
  return hint === 'motion' ? 'motion' : 'detail'
}

/** Capture constraints for the screen track: caps (the source is never upscaled). */
export function liveVideoConstraints({ fps }: Pick<LiveSettings, 'fps'>): MediaTrackConstraints {
  return {
    frameRate: { max: Math.min(fps, VIDEO_LIMITS.frameRate) },
    height: { max: VIDEO_LIMITS.shortSide },
    width: { max: VIDEO_LIMITS.longSide },
  }
}
/** What is being shared, from the track's `displaySurface` setting. */
export function liveSurfaceLabel(surface: string | undefined): string {
  if (surface === 'window') return i18n.t('share.window')
  if (surface === 'browser') return i18n.t('live.surface.browser')
  return i18n.t('live.surface.screen')
}

/** A time pen strokes may stay on a live, as the menus show it: "Never", "10 s", "1 min". */
export function drawFadeLabel(fade: DrawFade): string {
  if (fade === 0) return i18n.t('live.draw.fadeNever')
  return fade < 60 ? i18n.t('live.draw.seconds', { n: fade }) : i18n.t('live.draw.minutes', { n: fade / 60 })
}

/** The line under the choice: what happens to pen strokes with `fade`. */
export function drawFadeHint(fade: DrawFade): string {
  return fade === 0 ? i18n.t('live.draw.fadeNeverHint') : i18n.t('live.draw.fadeHint', { time: drawFadeLabel(fade) })
}

/** Elapsed live time: "4:07", or "1:02:09" past an hour. */
export function formatLiveTime(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const h = Math.floor(total / 3600)
  const m = Math.floor((total % 3600) / 60)
  const s = String(total % 60).padStart(2, '0')
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`
}
