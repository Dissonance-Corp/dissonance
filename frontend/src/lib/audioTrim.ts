/**
 * Cutting a soundboard sound out of a longer file, in the browser: decode it, draw
 * its waveform, keep a stretch of up to 10 s and encode that stretch as WAV.
 */

/** Longest sound the soundboard accepts, in seconds. */
export const MAX_SOUND_SECONDS = 10
/** Shortest stretch the trimmer allows, in seconds. */
export const MIN_SOUND_SECONDS = 0.3

export interface Selection {
  start: number
  end: number
}

/** Decodes an audio file (MP3, OGG, WAV…) into samples. */
export async function decodeAudioFile(file: File): Promise<AudioBuffer> {
  const Ctor = window.AudioContext ?? window.webkitAudioContext
  const ctx: AudioContext = new Ctor()
  try {
    return await ctx.decodeAudioData(await file.arrayBuffer())
  } finally {
    ctx.close().catch(() => {})
  }
}

/** Loudest absolute sample in each of `bars` equal slices of `samples`, 0..1. */
export function computePeaks(samples: Float32Array, bars: number): number[] {
  const size = Math.max(1, Math.floor(samples.length / bars))
  const peaks: number[] = []
  for (let b = 0; b < bars; b++) {
    let max = 0
    const from = b * size
    const to = Math.min(samples.length, from + size)
    for (let i = from; i < to; i++) {
      const v = Math.abs(samples[i])
      if (v > max) max = v
    }
    peaks.push(Math.min(1, max))
  }
  return peaks
}

/** The first `MAX_SOUND_SECONDS` (or the whole file when shorter). */
export function initialSelection(duration: number): Selection {
  return { start: 0, end: Math.min(duration, MAX_SOUND_SECONDS) }
}

/**
 * Keeps a selection inside the file and between the minimum and maximum length.
 * `moved` says which edge the user is dragging, so the other one stays put.
 */
export function clampSelection(sel: Selection, duration: number, moved: 'start' | 'end' | 'both'): Selection {
  const maxLen = Math.min(MAX_SOUND_SECONDS, duration)
  const minLen = Math.min(MIN_SOUND_SECONDS, duration)
  let { start, end } = sel

  if (moved === 'both') {
    const len = Math.min(maxLen, Math.max(minLen, end - start))
    start = Math.min(Math.max(0, start), duration - len)
    return { start, end: start + len }
  }
  start = Math.max(0, start)
  end = Math.min(duration, end)
  if (moved === 'start') {
    start = Math.min(start, end - minLen)
    start = Math.max(start, end - maxLen, 0)
  } else {
    end = Math.max(end, start + minLen)
    end = Math.min(end, start + maxLen, duration)
  }
  return { start, end }
}

/** Mixes all channels down to one. */
function toMono(buffer: AudioBuffer, from: number, to: number): Float32Array {
  const out = new Float32Array(to - from)
  for (let c = 0; c < buffer.numberOfChannels; c++) {
    const data = buffer.getChannelData(c)
    for (let i = from; i < to; i++) out[i - from] += data[i] / buffer.numberOfChannels
  }
  return out
}

/** 16-bit PCM mono WAV bytes of `samples`. */
export function encodeWav(samples: Float32Array, sampleRate: number): ArrayBuffer {
  const bytes = new ArrayBuffer(44 + samples.length * 2)
  const view = new DataView(bytes)
  const text = (offset: number, s: string) => {
    for (let i = 0; i < s.length; i++) view.setUint8(offset + i, s.charCodeAt(i))
  }
  text(0, 'RIFF')
  view.setUint32(4, 36 + samples.length * 2, true)
  text(8, 'WAVE')
  text(12, 'fmt ')
  view.setUint32(16, 16, true) // fmt chunk size
  view.setUint16(20, 1, true) // PCM
  view.setUint16(22, 1, true) // mono
  view.setUint32(24, sampleRate, true)
  view.setUint32(28, sampleRate * 2, true) // byte rate
  view.setUint16(32, 2, true) // block align
  view.setUint16(34, 16, true) // bits per sample
  text(36, 'data')
  view.setUint32(40, samples.length * 2, true)
  for (let i = 0; i < samples.length; i++) {
    const s = Math.max(-1, Math.min(1, samples[i]))
    view.setInt16(44 + i * 2, s < 0 ? s * 0x8000 : s * 0x7fff, true)
  }
  return bytes
}

/** The selected stretch as a mono WAV file, ready to upload. */
export function trimToWav(buffer: AudioBuffer, sel: Selection, name: string): File {
  const from = Math.max(0, Math.floor(sel.start * buffer.sampleRate))
  const to = Math.min(buffer.length, Math.ceil(sel.end * buffer.sampleRate))
  const wav = encodeWav(toMono(buffer, from, to), buffer.sampleRate)
  return new File([wav], `${name || 'som'}.wav`, { type: 'audio/wav' })
}

/** "0:03.4" */
export function formatSeconds(s: number): string {
  const m = Math.floor(s / 60)
  return `${m}:${(s - m * 60).toFixed(1).padStart(4, '0')}`
}
