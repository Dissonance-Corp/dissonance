/** The colour of a game, taken from its icon, to tint the "share this game" card. */

const BUCKETS = 12

function toHsl(r: number, g: number, b: number): { h: number; s: number; l: number } {
  const rn = r / 255
  const gn = g / 255
  const bn = b / 255
  const max = Math.max(rn, gn, bn)
  const min = Math.min(rn, gn, bn)
  const l = (max + min) / 2
  const d = max - min
  if (d === 0) return { h: 0, s: 0, l }
  const s = d / (1 - Math.abs(2 * l - 1))
  let h: number
  if (max === rn) h = ((gn - bn) / d) % 6
  else if (max === gn) h = (bn - rn) / d + 2
  else h = (rn - gn) / d + 4
  return { h: (h * 60 + 360) % 360, s, l }
}

function hex(n: number): string {
  return Math.round(Math.max(0, Math.min(255, n))).toString(16).padStart(2, '0')
}

function fromHsl(h: number, s: number, l: number): string {
  const c = (1 - Math.abs(2 * l - 1)) * s
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1))
  const m = l - c / 2
  const [r, g, b] =
    h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] : h < 180 ? [0, c, x] : h < 240 ? [0, x, c] : h < 300 ? [x, 0, c] : [c, 0, x]
  return `#${hex((r + m) * 255)}${hex((g + m) * 255)}${hex((b + m) * 255)}`
}

/**
 * The most present vivid colour of an icon, as "#rrggbb", or null for a grey/empty icon.
 * `data` is RGBA pixels (canvas ImageData). Greys, near-black and near-white are ignored,
 * and the result is brought to a lightness that reads well on the dark card.
 */
export function accentFromPixels(data: ArrayLike<number>): string | null {
  const weight = new Array<number>(BUCKETS).fill(0)
  const sum = Array.from({ length: BUCKETS }, () => [0, 0, 0, 0]) // r, g, b, weight

  for (let i = 0; i + 3 < data.length; i += 4) {
    if (data[i + 3] < 200) continue
    const { h, s, l } = toHsl(data[i], data[i + 1], data[i + 2])
    if (s < 0.3 || l < 0.2 || l > 0.85) continue
    const w = s * (1 - Math.abs(2 * l - 1))
    const bucket = Math.min(BUCKETS - 1, Math.floor(h / (360 / BUCKETS)))
    weight[bucket] += w
    sum[bucket][0] += data[i] * w
    sum[bucket][1] += data[i + 1] * w
    sum[bucket][2] += data[i + 2] * w
    sum[bucket][3] += w
  }

  let best = -1
  for (let b = 0; b < BUCKETS; b++) if (best < 0 || weight[b] > weight[best]) best = b
  if (best < 0 || sum[best][3] === 0) return null

  const [r, g, b, w] = sum[best]
  const { h, s } = toHsl(r / w, g / w, b / w)
  return fromHsl(h, Math.min(0.85, Math.max(0.55, s)), 0.58)
}

/** Reads an icon (a data: URL) and resolves to its accent colour; null when it cannot be read. */
export function accentFromIcon(src: string): Promise<string | null> {
  return src.startsWith('data:image/') ? accentFromImage(src) : Promise.resolve(null)
}

/**
 * Same as `accentFromIcon` for any image address. Only pass pictures that ship with the app:
 * what comes from outside goes through `accentFromIcon`, which accepts data: URLs only.
 */
export function accentFromImage(src: string): Promise<string | null> {
  return new Promise((resolve) => {
    const img = new Image()
    img.onload = () => {
      try {
        const canvas = document.createElement('canvas')
        canvas.width = 32
        canvas.height = 32
        const ctx = canvas.getContext('2d', { willReadFrequently: true })
        if (!ctx) return resolve(null)
        ctx.drawImage(img, 0, 0, 32, 32)
        resolve(accentFromPixels(ctx.getImageData(0, 0, 32, 32).data))
      } catch {
        resolve(null)
      }
    }
    img.onerror = () => resolve(null)
    img.src = src
  })
}
