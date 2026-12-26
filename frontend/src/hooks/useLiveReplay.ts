import { useEffect, useRef, useState } from 'react'
import type { Room, Track } from 'livekit-client'
import { createCallMix } from '@/lib/replayAudio'
import { replaySupported, startReplay, type LiveRecorder } from '@/lib/liveReplay'
import { toast } from '@/stores/toastStore'

/**
 * Keeps the last 30 s of the live on the stage while it is there (`liveReplay.ts`), and gives
 * back the way to clip them. Nothing runs where the browser can't do it.
 */
export function useLiveReplay(room: Room | null, sharer: string | undefined, screen: Track | undefined): LiveRecorder | null {
  const recorder = useRef<LiveRecorder | null>(null)
  const [current, setCurrent] = useState<LiveRecorder | null>(null)
  const video = screen?.mediaStreamTrack
  useEffect(() => {
    if (!video || !room || !sharer || !replaySupported()) return
    // The clip's sound is the call's: every mic, the live's sound, the soundboard.
    const mix = createCallMix(room, sharer)
    let rec: LiveRecorder
    try {
      rec = startReplay(video, mix?.track ?? null)
    } catch (e) {
      console.warn('[Dissonance:Replay] could not start:', e)
      mix?.stop()
      return
    }
    recorder.current = rec
    setCurrent(rec)
    return () => {
      rec.stop()
      mix?.stop()
      if (recorder.current === rec) recorder.current = null
      setCurrent(null)
    }
  }, [video, room, sharer])
  return current
}

export interface Clip {
  blob: Blob
  url: string
  seconds: number
  name: string
}

/** Turns the kept seconds into a clip; null (with a message) when there is nothing yet. */
export async function takeClip(recorder: LiveRecorder, name: string, t: (k: string) => string): Promise<Clip | null> {
  const seconds = recorder.seconds()
  if (seconds < 1) {
    toast.info(t('call.clipEmpty'))
    return null
  }
  try {
    const blob = await recorder.clip()
    if (!blob) {
      toast.info(t('call.clipEmpty'))
      return null
    }
    return { blob, url: URL.createObjectURL(blob), seconds, name }
  } catch (e) {
    console.warn('[Dissonance:Replay] clip failed:', e)
    toast.error(t('call.clipFailed'))
    return null
  }
}

