/**
 * Still pictures of lives, so people can see what someone is streaming before they choose to
 * watch it (the live itself is only received after "Assistir live").
 *
 * Whoever is live sends a small JPEG of their screen to the server every 30 seconds (the first
 * one a couple of seconds after going live). The server keeps the last one for a few minutes;
 * a live that ended removes it. Everyone else loads it with `liveThumbnailUrl`.
 */

import { useVoiceStore } from '@/stores/voiceStore'

export const THUMBNAIL_INTERVAL_MS = 30_000
const FIRST_THUMBNAIL_MS = 2_000
const THUMBNAIL_WIDTH = 480
const JPEG_QUALITY = 0.65

let channelId: string | null = null
let getTrack: (() => MediaStreamTrack | undefined) | null = null
let firstTimer: ReturnType<typeof setTimeout> | null = null
let intervalTimer: ReturnType<typeof setInterval> | null = null

function endpoint(channel: string) {
  return `/api/channels/${encodeURIComponent(channel)}/live/thumbnail`
}

/** The picture of `userId`'s live in `channel`. `version` changes the URL so it is fetched again. */
export function liveThumbnailUrl(channel: string, userId: string, version: number) {
  return `/api/channels/${encodeURIComponent(channel)}/live/${encodeURIComponent(userId)}/thumbnail?v=${version}`
}

/** Which picture to load now: changes every `THUMBNAIL_INTERVAL_MS`. */
export function thumbnailVersion(now = Date.now()) {
  return Math.floor(now / THUMBNAIL_INTERVAL_MS)
}

/** Draws one frame of `track` on a small canvas and returns it as a JPEG data URL. */
async function capture(track: MediaStreamTrack): Promise<string | null> {
  if (track.readyState !== 'live') return null
  const video = document.createElement('video')
  video.muted = true
  video.playsInline = true
  video.srcObject = new MediaStream([track])
  try {
    await video.play()
    if (video.readyState < 2) {
      await new Promise<void>((resolve) => {
        video.onloadeddata = () => resolve()
        setTimeout(resolve, 1500)
      })
    }
    if (!video.videoWidth || !video.videoHeight) return null
    const width = Math.min(THUMBNAIL_WIDTH, video.videoWidth)
    const height = Math.round((width * video.videoHeight) / video.videoWidth)
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height
    const context = canvas.getContext('2d')
    if (!context) return null
    context.drawImage(video, 0, 0, width, height)
    return canvas.toDataURL('image/jpeg', JPEG_QUALITY)
  } catch {
    return null
  } finally {
    video.pause()
    video.srcObject = null
  }
}

async function sendThumbnail() {
  const channel = channelId
  const track = getTrack?.()
  if (!channel || !track) return
  const image = await capture(track)
  if (!image || channel !== channelId) return
  try {
    await fetch(endpoint(channel), {
      method: 'PUT',
      credentials: 'include',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ image }),
    })
  } catch {
    // Offline for a moment: the next picture goes in 30 seconds.
  }
}

function clearTimers() {
  if (firstTimer) clearTimeout(firstTimer)
  if (intervalTimer) clearInterval(intervalTimer)
  firstTimer = null
  intervalTimer = null
}

/**
 * Starts sending pictures of my live in `channel`. `track` returns the live's current video
 * (read each time: the shared screen can be switched while live).
 */
export function startLiveThumbnails(channel: string, track: () => MediaStreamTrack | undefined) {
  stopLiveThumbnails()
  channelId = channel
  getTrack = track
  firstTimer = setTimeout(() => void sendThumbnail(), FIRST_THUMBNAIL_MS)
  intervalTimer = setInterval(() => void sendThumbnail(), THUMBNAIL_INTERVAL_MS)
}

/** Stops sending and removes the last picture from the server. */
export function stopLiveThumbnails() {
  const channel = channelId
  clearTimers()
  channelId = null
  getTrack = null
  if (channel) {
    fetch(endpoint(channel), { method: 'DELETE', credentials: 'include' }).catch(() => {})
  }
}

// However the live ends (stop button, the browser's "stop sharing", leaving the call), the
// pictures stop with it.
useVoiceStore.subscribe((now, before) => {
  if (before.isScreenSharing && !now.isScreenSharing) stopLiveThumbnails()
})
