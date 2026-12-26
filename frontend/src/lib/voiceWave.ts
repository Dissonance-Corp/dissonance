/**
 * The audio track behind the voice panel: turns a microphone spectrum into bar heights.
 *
 * Bars mirror out from the middle like the Dissonance mark: the centre shows the
 * low voice frequencies, the edges the high ones, so a voice draws two lobes.
 */

/** Voice range in analyser bins (~47 Hz each at 48 kHz, fftSize 1024): ~90 Hz to ~4 kHz. */
export const VOICE_BIN_START = 2
export const VOICE_BIN_END = 86

/** Resting height (0..1) of a bar in silence, so the track never disappears. */
export const WAVE_REST = 0.08

/**
 * Heights (0..1) for `count` bars from a byte spectrum. Bands are log-spaced, as
 * hearing is, and quiet bands are pushed down so background hiss stays flat.
 */
export function spectrumToBars(spectrum: ArrayLike<number>, count: number): number[] {
  const half = Math.ceil(count / 2)
  const bands: number[] = []
  const ratio = VOICE_BIN_END / VOICE_BIN_START
  for (let k = 0; k < half; k++) {
    const from = Math.floor(VOICE_BIN_START * ratio ** (k / half))
    const to = Math.max(from + 1, Math.floor(VOICE_BIN_START * ratio ** ((k + 1) / half)))
    let sum = 0
    for (let b = from; b < to; b++) sum += spectrum[b] ?? 0
    const level = sum / (to - from) / 255
    bands.push(WAVE_REST + (1 - WAVE_REST) * level ** 1.6)
  }
  // Mirror: the middle bar(s) take band 0, the outer bars the last band.
  const centre = (count - 1) / 2
  return Array.from({ length: count }, (_, i) => bands[Math.min(half - 1, Math.floor(Math.abs(i - centre)))])
}

/** Eases `current` toward `target`: rises fast with the voice, falls slower. */
export function smoothBars(current: number[], target: number[]): number[] {
  return target.map((t, i) => {
    const c = current[i] ?? WAVE_REST
    return c + (t - c) * (t > c ? 0.6 : 0.18)
  })
}
