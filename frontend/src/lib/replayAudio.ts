import { RoomEvent, Track, type Participant, type Room } from 'livekit-client'
import { onSoundPlayed } from '@/lib/soundboard'

/**
 * The sound of a clip (`liveReplay.ts`): the call as it was, mixed into one track. The
 * microphone of everyone in the room (mine too), the sound of the live being clipped, and every
 * soundboard sound played meanwhile. People who arrive, leave or turn the mic on come in and
 * out of the mix as it runs; the track itself stays the same, so the recording never restarts.
 */
export interface CallMix {
  track: MediaStreamTrack
  stop(): void
}

type CapturableAudio = HTMLAudioElement & { captureStream?: () => MediaStream }

export function createCallMix(room: Room, sharer: string): CallMix | null {
  const Context = globalThis.AudioContext
  if (!Context) return null
  const ctx = new Context({ sampleRate: 48_000 })
  const out = ctx.createMediaStreamDestination()
  const sources = new Map<string, MediaStreamAudioSourceNode>()

  const add = (key: string, track: MediaStreamTrack) => {
    if (sources.has(key) || track.readyState === 'ended') return
    try {
      const node = ctx.createMediaStreamSource(new MediaStream([track]))
      node.connect(out)
      sources.set(key, node)
    } catch (e) {
      console.warn('[Dissonance:Replay] could not mix a sound in:', e)
    }
  }
  const remove = (key: string) => {
    sources.get(key)?.disconnect()
    sources.delete(key)
  }

  // Everyone's microphone and the live's own sound, as the room has them now.
  const sync = () => {
    const wanted = new Map<string, MediaStreamTrack>()
    const take = (p: Participant) =>
      p.trackPublications.forEach((pub) => {
        const track = pub.track?.mediaStreamTrack
        if (!track || pub.kind !== Track.Kind.Audio) return
        const mic = pub.source === Track.Source.Microphone
        const live = pub.source === Track.Source.ScreenShareAudio && p.identity === sharer
        if (mic || live) wanted.set(`track:${pub.trackSid}`, track)
      })
    take(room.localParticipant)
    room.remoteParticipants.forEach(take)
    for (const key of [...sources.keys()]) if (key.startsWith('track:') && !wanted.has(key)) remove(key)
    wanted.forEach((track, key) => add(key, track))
  }
  const events = [
    RoomEvent.TrackSubscribed,
    RoomEvent.TrackUnsubscribed,
    RoomEvent.LocalTrackPublished,
    RoomEvent.LocalTrackUnpublished,
    RoomEvent.ParticipantDisconnected,
  ] as const
  events.forEach((e) => room.on(e, sync))
  sync()

  // The soundboard plays through audio elements: their sound is captured while they play.
  let soundN = 0
  const stopSounds = onSoundPlayed((el: CapturableAudio) => {
    const key = `sound:${soundN++}`
    const grab = () => {
      const track = el.captureStream?.().getAudioTracks()[0]
      if (track) add(key, track)
    }
    if (el.readyState >= 2) grab()
    else el.addEventListener('playing', grab, { once: true })
    for (const end of ['ended', 'pause', 'error']) el.addEventListener(end, () => remove(key), { once: true })
  })

  void ctx.resume().catch(() => {})
  return {
    track: out.stream.getAudioTracks()[0],
    stop() {
      events.forEach((e) => room.off(e, sync))
      stopSounds()
      sources.forEach((node) => node.disconnect())
      sources.clear()
      void ctx.close().catch(() => {})
    },
  }
}
