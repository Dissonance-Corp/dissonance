/**
 * The square of a picture that becomes someone's photo. Where it is, kept as the picture's own
 * pixels, so it doesn't depend on how big it is drawn. The native app has the same arithmetic
 * (`views/avatar_crop.rs`).
 */

export const MAX_ZOOM = 4
/** The photo's side: nowhere in the app is it shown bigger. A smaller crop is not scaled up. */
export const PHOTO_SIDE = 512

export interface Crop {
  /** 1: the biggest square that fits. */
  zoom: number
  /** The square's centre. */
  cx: number
  cy: number
}

export interface Square {
  x: number
  y: number
  side: number
}

export function startCrop(width: number, height: number): Crop {
  return { zoom: 1, cx: width / 2, cy: height / 2 }
}

/** The same crop with its zoom in range and its square inside the picture. */
export function clampCrop(width: number, height: number, crop: Crop): Crop {
  const zoom = Math.min(MAX_ZOOM, Math.max(1, crop.zoom))
  const half = Math.min(width, height) / zoom / 2
  const inside = (value: number, size: number) => Math.min(size - half, Math.max(half, value))
  return { zoom, cx: inside(crop.cx, width), cy: inside(crop.cy, height) }
}

export function cropSquare(width: number, height: number, crop: Crop): Square {
  const { zoom, cx, cy } = clampCrop(width, height, crop)
  const side = Math.min(width, height) / zoom
  return { x: cx - side / 2, y: cy - side / 2, side }
}

/** The picture dragged by `dx`, `dy` screen pixels, with the square drawn `frame` pixels wide. */
export function dragCrop(width: number, height: number, crop: Crop, dx: number, dy: number, frame: number): Crop {
  const perPixel = Math.min(width, height) / crop.zoom / frame
  return clampCrop(width, height, { ...crop, cx: crop.cx - dx * perPixel, cy: crop.cy - dy * perPixel })
}

export function zoomCrop(width: number, height: number, crop: Crop, zoom: number): Crop {
  return clampCrop(width, height, { ...crop, zoom })
}

/** An animated picture would stop moving if it were cropped: it is used whole. */
export function canCrop(file: Pick<File, 'type'>): boolean {
  return file.type !== 'image/gif' && file.type !== 'image/svg+xml'
}

/** The square, as a file to upload. Throws when the browser can't draw the picture. */
export async function cutOut(image: HTMLImageElement, square: Square): Promise<File> {
  const side = Math.max(1, Math.min(PHOTO_SIDE, Math.round(square.side)))
  const canvas = document.createElement('canvas')
  canvas.width = side
  canvas.height = side
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('no canvas')
  ctx.imageSmoothingQuality = 'high'
  ctx.drawImage(image, square.x, square.y, square.side, square.side, 0, 0, side, side)
  // Browsers without WebP encoding answer with a PNG: as good here.
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/webp', 0.92))
  if (!blob) throw new Error('no picture')
  return new File([blob], blob.type === 'image/webp' ? 'avatar.webp' : 'avatar.png', { type: blob.type })
}
