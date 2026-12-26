/**
 * Background blur for the camera, with LiveKit's official track processors
 * (MediaPipe segmentation running locally — nothing leaves the machine).
 * Needs Chromium's insertable streams; `cameraBlurSupported` says whether
 * this browser can do it.
 *
 * The processors (and MediaPipe in them, ~150 KB) load only when blur is turned on: the
 * support check below is theirs (`supportsBackgroundProcessors`), copied so that knowing
 * whether to offer it doesn't load them.
 */

import type { LocalVideoTrack } from 'livekit-client'

/** How strong the blur is (CSS blur radius, like Discord's stronger one). */
export const BLUR_RADIUS = 15

export function cameraBlurSupported(): boolean {
  try {
    const streams = typeof MediaStreamTrackGenerator !== 'undefined' && typeof MediaStreamTrackProcessor !== 'undefined'
    const canvasFallback =
      typeof HTMLCanvasElement !== 'undefined' && typeof VideoFrame !== 'undefined' && 'captureStream' in HTMLCanvasElement.prototype
    const transformer =
      typeof OffscreenCanvas !== 'undefined' &&
      typeof VideoFrame !== 'undefined' &&
      typeof createImageBitmap !== 'undefined' &&
      !!document.createElement('canvas').getContext('webgl2')
    return (streams || canvasFallback) && transformer
  } catch {
    return false
  }
}

/** Puts the published camera track in (or out of) the blurred state. */
export async function syncCameraBlur(track: LocalVideoTrack, enabled: boolean): Promise<void> {
  if (!cameraBlurSupported()) return
  const active = Boolean(track.getProcessor())
  if (enabled && !active) {
    const { BackgroundBlur } = await import('@livekit/track-processors')
    await track.setProcessor(BackgroundBlur(BLUR_RADIUS))
  } else if (!enabled && active) {
    await track.stopProcessor()
  }
}
