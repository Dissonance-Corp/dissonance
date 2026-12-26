/**
 * Shrinks pictures before they are uploaded: scales the longest side down to
 * MAX_SIDE, re-encodes as WebP and keeps the result only when it is really smaller.
 * The server runs the same kind of pass, so any failure here just sends the original.
 */

export const MAX_SIDE = 2048
export const WEBP_QUALITY = 0.82
/** The optimized file must be at most this fraction of the original to replace it. */
export const MIN_GAIN = 0.9

// GIF (may be animated) and SVG (vector) are never touched.
const OPTIMIZABLE = new Set(['image/jpeg', 'image/png', 'image/webp'])

export function isOptimizable(type: string): boolean {
  return OPTIMIZABLE.has(type)
}

/** Size that fits inside `max` x `max` keeping the aspect ratio; never scales up. */
export function fitWithin(width: number, height: number, max: number = MAX_SIDE): { width: number; height: number } {
  const longest = Math.max(width, height)
  if (longest <= max) return { width, height }
  const scale = max / longest
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) }
}

/** The optimized copy is kept when the picture was scaled down or it saves enough bytes. */
export function worthKeeping(originalSize: number, optimizedSize: number, resized: boolean): boolean {
  if (optimizedSize <= 0) return false
  if (resized) return optimizedSize < originalSize
  return optimizedSize <= originalSize * MIN_GAIN
}

export function webpName(name: string): string {
  const dot = name.lastIndexOf('.')
  const base = dot > 0 ? name.slice(0, dot) : name
  return `${base}.webp`
}

/** Returns the optimized file, or `file` itself when it is not an image we handle or nothing is gained. */
export async function optimizeImage(file: File): Promise<File> {
  if (!isOptimizable(file.type)) return file
  if (typeof createImageBitmap !== 'function' || typeof document === 'undefined') return file

  let bitmap: ImageBitmap | null = null
  try {
    bitmap = await createImageBitmap(file, { imageOrientation: 'from-image' })
    const target = fitWithin(bitmap.width, bitmap.height)
    const resized = target.width !== bitmap.width || target.height !== bitmap.height

    const canvas = document.createElement('canvas')
    canvas.width = target.width
    canvas.height = target.height
    const ctx = canvas.getContext('2d')
    if (!ctx) return file
    ctx.drawImage(bitmap, 0, 0, target.width, target.height)

    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/webp', WEBP_QUALITY))
    // Browsers without WebP encoding fall back to PNG; that would not be a win.
    if (!blob || blob.type !== 'image/webp' || !worthKeeping(file.size, blob.size, resized)) return file

    return new File([blob], webpName(file.name), { type: 'image/webp', lastModified: file.lastModified })
  } catch (err) {
    console.warn('Image optimization skipped:', err)
    return file
  } finally {
    bitmap?.close()
  }
}
