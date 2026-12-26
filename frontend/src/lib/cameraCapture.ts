/**
 * How the camera is captured.
 *
 * The picture should come out the way the device is held: upright on a phone, landscape
 * on a computer. Never above 720p/30 fps (`VIDEO_LIMITS`): an HD webcam would otherwise
 * open at 1080p on its own.
 *
 * - Computer: landscape, 1280x720.
 * - Android: also 1280x720. Chrome on Android matches the size against the sensor, which
 *   is always landscape, and only then turns the picture to how the phone is held. Asking
 *   for 720x1280 there made it crop a thin landscape strip out of the upright picture
 *   (a zoomed-in forehead). Asking for the sensor's shape gives the whole upright picture.
 * - iPhone and iPad: portrait, 720x1280. Safari takes the size as already turned.
 */
import type { VideoCaptureOptions } from 'livekit-client'
import { VIDEO_LANDSCAPE, VIDEO_LIMITS } from '@/lib/videoLimits'

export type CameraFacing = 'user' | 'environment'

/** Which kind of device is capturing, as far as the camera's shape goes. */
export type CameraDevice = 'computer' | 'android' | 'apple'

/** 9:16, the shape of a phone held upright. */
export const PORTRAIT_RESOLUTION = {
  width: VIDEO_LIMITS.shortSide,
  height: VIDEO_LIMITS.longSide,
  frameRate: VIDEO_LIMITS.frameRate,
} as const

/** 16:9, the shape of a computer's webcam and of a phone's sensor. */
export const LANDSCAPE_RESOLUTION = { ...VIDEO_LANDSCAPE, frameRate: VIDEO_LIMITS.frameRate } as const

/** Tells Android and Apple phones/tablets apart from computers. */
export function cameraDevice(nav: Pick<Navigator, 'userAgent' | 'maxTouchPoints'> = navigator): CameraDevice {
  if (typeof nav === 'undefined') return 'computer'
  const ua = nav.userAgent || ''
  if (/Android/i.test(ua)) return 'android'
  if (/iPhone|iPad|iPod/i.test(ua)) return 'apple'
  // iPadOS reports itself as a Mac: the touch screen is what gives it away.
  if (/Macintosh/i.test(ua) && (nav.maxTouchPoints ?? 0) > 1) return 'apple'
  return 'computer'
}

/**
 * Options for turning the camera on (no `facing`: the default, front camera) or for
 * flipping it to the other lens. The resolution is repeated on every flip: a restart
 * replaces the constraints entirely.
 */
export function cameraCaptureOptions(device: CameraDevice, facing?: CameraFacing): VideoCaptureOptions {
  const resolution = device === 'apple' ? PORTRAIT_RESOLUTION : LANDSCAPE_RESOLUTION
  const options: VideoCaptureOptions = { resolution: { ...resolution } }
  if (facing) options.facingMode = facing
  return options
}

/** True when the picture is taller than it is wide. Unknown sizes (0) are not portrait. */
export function isPortrait(width: number, height: number): boolean {
  return width > 0 && height > width
}
