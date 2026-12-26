/**
 * Where the picture really is inside a <video> element.
 *
 * With `object-fit: contain` the picture is smaller than the element (black bars) and with
 * `cover` it is larger (cropped), and every viewer has a different element size. Drawings are
 * stored relative to the PICTURE (the captured screen or window), which is the same for
 * everyone, so a point means the same place on the sharer's screen no matter the viewer's tile.
 */

export interface Box {
  left: number
  top: number
  width: number
  height: number
}

export type VideoFit = 'contain' | 'cover'

/** The picture's box, in the same coordinates as `element` (centred, like the default object-position). */
export function videoContentRect(element: Box, videoWidth: number, videoHeight: number, fit: VideoFit): Box {
  if (!(videoWidth > 0) || !(videoHeight > 0) || !(element.width > 0) || !(element.height > 0)) return element
  const fitWidth = element.width / videoWidth
  const fitHeight = element.height / videoHeight
  const scale = fit === 'cover' ? Math.max(fitWidth, fitHeight) : Math.min(fitWidth, fitHeight)
  const width = videoWidth * scale
  const height = videoHeight * scale
  return {
    left: element.left + (element.width - width) / 2,
    top: element.top + (element.height - height) / 2,
    width,
    height,
  }
}

const clamp01 = (value: number) => Math.min(Math.max(value, 0), 1)

/** A pointer position (client coordinates) as 0..1 over the picture, kept inside it. */
export function toNormalized(clientX: number, clientY: number, content: Box) {
  return {
    x: clamp01((clientX - content.left) / content.width),
    y: clamp01((clientY - content.top) / content.height),
  }
}

/** A normalised point as a position (client coordinates) on screen. */
export function fromNormalized(x: number, y: number, content: Box) {
  return { x: content.left + x * content.width, y: content.top + y * content.height }
}
