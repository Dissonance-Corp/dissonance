import type { Room } from 'livekit-client'
import { playSound } from '@/lib/soundEffects'
import { useVoiceStore } from '@/stores/voiceStore'

/**
 * "Someone started / stopped watching your live". The one who hears it is the person streaming:
 * when I press "Assistir" (or "Parar de assistir") on someone's live, a message goes only to them,
 * and their client plays the rising (or falling) two notes.
 */
export const LIVE_WATCH_TOPIC = 'dissonance-live-watch'

interface LiveWatchEvent {
  watching: boolean
}

/** Tells each streamer whose live entered or left `now` (compared with `before`). */
export function announceWatchChanges(room: Room, before: string[], now: string[]) {
  const send = (identity: string, watching: boolean) => {
    // Their live already ended or they left: nobody to tell.
    if (!room.remoteParticipants.has(identity)) return
    const event: LiveWatchEvent = { watching }
    room.localParticipant
      .publishData(new TextEncoder().encode(JSON.stringify(event)), {
        reliable: true,
        topic: LIVE_WATCH_TOPIC,
        destinationIdentities: [identity],
      })
      .catch((e) => console.warn('[Dissonance:Voice] Could not tell the streamer:', e))
  }
  for (const identity of now) if (!before.includes(identity)) send(identity, true)
  for (const identity of before) if (!now.includes(identity)) send(identity, false)
}

/** Someone told me they started or stopped watching my live. */
export function receiveLiveWatch(payload: Uint8Array) {
  let event: LiveWatchEvent
  try {
    event = JSON.parse(new TextDecoder().decode(payload))
  } catch {
    return
  }
  if (typeof event?.watching !== 'boolean') return
  const { isScreenSharing, isDeafened } = useVoiceStore.getState()
  // Only while I'm live (a late message after my live ended says nothing), and not while deafened.
  if (!isScreenSharing || isDeafened) return
  playSound(event.watching ? 'watchStart' : 'watchStop')
}
