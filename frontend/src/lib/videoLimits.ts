/**
 * The one place that says how much video Dissonance sends: 720p at 30 fps, for cameras and
 * screen shares alike. Everything that captures or publishes video reads these values.
 *
 * "720p" means a picture that fits 1280x720, in either orientation (a phone camera held
 * upright is 720x1280).
 */
export const VIDEO_LIMITS = { longSide: 1280, shortSide: 720, frameRate: 30 } as const

/** Landscape size, as capture options want it. */
export const VIDEO_LANDSCAPE = { width: VIDEO_LIMITS.longSide, height: VIDEO_LIMITS.shortSide } as const

/**
 * How many times too big a picture is for the limit (1 = it fits). A 1920x1080 capture
 * gives 1.5; 3840x2160 gives 3. Unknown sizes (0) fit.
 */
export function videoDownscaleFactor(width: number, height: number): number {
  const long = Math.max(width, height)
  const short = Math.min(width, height)
  if (long <= 0 || short <= 0) return 1
  return Math.max(1, long / VIDEO_LIMITS.longSide, short / VIDEO_LIMITS.shortSide)
}

/**
 * Holds a sender's layers to the limit: no layer is bigger than 720p (each is scaled down
 * at least by `factor`) and none goes past 30 fps. It only ever tightens, so applying it
 * twice changes nothing. Returns whether anything changed.
 */
export function capEncodings(encodings: RTCRtpEncodingParameters[], factor: number): boolean {
  let changed = false
  for (const encoding of encodings) {
    const scale = encoding.scaleResolutionDownBy ?? 1
    if (factor > scale) {
      encoding.scaleResolutionDownBy = factor
      changed = true
    }
    if ((encoding.maxFramerate ?? Infinity) > VIDEO_LIMITS.frameRate) {
      encoding.maxFramerate = VIDEO_LIMITS.frameRate
      changed = true
    }
  }
  return changed
}
