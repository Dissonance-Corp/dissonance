/**
 * Dominant colour of an avatar, used to tint voice-call cards (like Discord mobile).
 *
 * `computeDominantColor` is pure (pixels in, colour out) so it can be unit tested.
 * `getAvatarColor` loads the image in the browser and caches the result.
 */

export interface Rgb {
  r: number
  g: number
  b: number
}

/** Colour used when an avatar is missing or cannot be read (matches the app's dark theme). */
export const FALLBACK_TILE_COLOR: Rgb = { r: 43, g: 45, b: 51 }

const SAMPLE_SIZE = 32
/** Bucket size per channel: 32 -> 8 buckets per channel, 512 colour groups. */
const BUCKET = 32

function rgbToSaturation({ r, g, b }: Rgb): number {
  const max = Math.max(r, g, b)
  const min = Math.min(r, g, b)
  return max === 0 ? 0 : (max - min) / max
}

/**
 * Picks the most common colour in an RGBA pixel buffer.
 *
 * Pixels are grouped into coarse buckets; the largest bucket wins and its real
 * average colour is returned. Transparent pixels are ignored. Near-white and
 * near-black pixels are down-weighted so a white background does not beat a
 * coloured subject, but they still win when the image is mostly white or black.
 */
export function computeDominantColor(data: ArrayLike<number>): Rgb | null {
  const buckets = new Map<number, { count: number; r: number; g: number; b: number }>()

  for (let i = 0; i + 3 < data.length; i += 4) {
    const a = data[i + 3]
    if (a < 128) continue

    const r = data[i]
    const g = data[i + 1]
    const b = data[i + 2]

    const max = Math.max(r, g, b)
    const min = Math.min(r, g, b)
    const isNeutralExtreme = max - min < 24 && (max > 232 || max < 28)
    const weight = isNeutralExtreme ? 0.25 : 1

    const key = ((r / BUCKET) | 0) * 64 + ((g / BUCKET) | 0) * 8 + ((b / BUCKET) | 0)
    const bucket = buckets.get(key)
    if (bucket) {
      bucket.count += weight
      bucket.r += r * weight
      bucket.g += g * weight
      bucket.b += b * weight
    } else {
      buckets.set(key, { count: weight, r: r * weight, g: g * weight, b: b * weight })
    }
  }

  let best: { count: number; r: number; g: number; b: number } | null = null
  for (const bucket of buckets.values()) {
    if (!best || bucket.count > best.count) best = bucket
  }
  if (!best || best.count === 0) return null

  return {
    r: Math.round(best.r / best.count),
    g: Math.round(best.g / best.count),
    b: Math.round(best.b / best.count),
  }
}

/**
 * Softens a colour so white text and the dark name badge stay readable on top of it:
 * keeps the hue, caps the brightness and trims very strong saturation.
 */
export function toTileColor({ r, g, b }: Rgb): Rgb {
  const max = Math.max(r, g, b)
  const targetMax = Math.min(max, 190)
  const scale = max === 0 ? 0 : targetMax / max
  let out = { r: r * scale, g: g * scale, b: b * scale }

  if (rgbToSaturation(out) > 0.7) {
    const mean = (out.r + out.g + out.b) / 3
    const k = 0.8
    out = {
      r: mean + (out.r - mean) * k,
      g: mean + (out.g - mean) * k,
      b: mean + (out.b - mean) * k,
    }
  }

  // Avoid tiles that vanish into the black call background.
  const floor = 46
  const hi = Math.max(out.r, out.g, out.b)
  if (hi < floor) {
    const lift = hi === 0 ? floor : floor / hi
    out = hi === 0 ? { r: floor, g: floor, b: floor } : { r: out.r * lift, g: out.g * lift, b: out.b * lift }
  }

  return { r: Math.round(out.r), g: Math.round(out.g), b: Math.round(out.b) }
}

export function rgbToCss({ r, g, b }: Rgb, alpha = 1): string {
  return alpha === 1 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${alpha})`
}

const cache = new Map<string, Promise<Rgb>>()

function loadAndSample(url: string): Promise<Rgb> {
  return new Promise((resolve) => {
    const img = new Image()
    // Needed to read pixels of images from another origin (the server must send CORS headers).
    img.crossOrigin = 'anonymous'
    img.decoding = 'async'

    img.onload = () => {
      try {
        const canvas = document.createElement('canvas')
        canvas.width = SAMPLE_SIZE
        canvas.height = SAMPLE_SIZE
        const ctx = canvas.getContext('2d', { willReadFrequently: true })
        if (!ctx) return resolve(FALLBACK_TILE_COLOR)
        ctx.drawImage(img, 0, 0, SAMPLE_SIZE, SAMPLE_SIZE)
        const { data } = ctx.getImageData(0, 0, SAMPLE_SIZE, SAMPLE_SIZE)
        const dominant = computeDominantColor(data)
        resolve(dominant ? toTileColor(dominant) : FALLBACK_TILE_COLOR)
      } catch {
        // Tainted canvas (cross-origin image without CORS) or unreadable data.
        resolve(FALLBACK_TILE_COLOR)
      }
    }
    img.onerror = () => resolve(FALLBACK_TILE_COLOR)
    img.src = url
  })
}

/** Resolves with the tile colour for an avatar URL. Never rejects; results are cached. */
export function getAvatarColor(url: string | null | undefined): Promise<Rgb> {
  if (!url) return Promise.resolve(FALLBACK_TILE_COLOR)
  let pending = cache.get(url)
  if (!pending) {
    pending = loadAndSample(url)
    cache.set(url, pending)
  }
  return pending
}
