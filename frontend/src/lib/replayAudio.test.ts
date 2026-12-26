import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { EventEmitter } from 'events'
import { Track, type Room } from 'livekit-client'

vi.mock('@/lib/soundboard', () => {
  const listeners = new Set<(el: HTMLAudioElement) => void>()
  return {
    onSoundPlayed: (l: (el: HTMLAudioElement) => void) => {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    __play: (el: HTMLAudioElement) => listeners.forEach((l) => l(el)),
  }
})

import { createCallMix } from './replayAudio'
import * as soundboard from '@/lib/soundboard'

/** Which tracks are connected to the mix right now (by id). */
let connected: Set<string>

class FakeContext {
  createMediaStreamDestination() {
    return { stream: { getAudioTracks: () => [{ id: 'mix' }] } }
  }
  createMediaStreamSource(stream: { getTracks: () => { id: string }[] }) {
    const id = stream.getTracks()[0].id
    return {
      connect: () => connected.add(id),
      disconnect: () => connected.delete(id),
    }
  }
  resume() {
    return Promise.resolve()
  }
  close() {
    return Promise.resolve()
  }
}

const track = (id: string) => ({ id, readyState: 'live' }) as unknown as MediaStreamTrack
const pub = (sid: string, source: Track.Source, id: string) => ({ trackSid: sid, kind: Track.Kind.Audio, source, track: { mediaStreamTrack: track(id) } })
const person = (identity: string, pubs: ReturnType<typeof pub>[]) => ({ identity, trackPublications: new Map(pubs.map((p) => [p.trackSid, p])) })

beforeEach(() => {
  connected = new Set()
  vi.stubGlobal('AudioContext', FakeContext)
  vi.stubGlobal('MediaStream', class {
    constructor(private tracks: { id: string }[]) {}
    getTracks() {
      return this.tracks
    }
  })
})
afterEach(() => vi.unstubAllGlobals())

describe('createCallMix', () => {
  it('mixes every mic, only the clipped live’s sound, and the soundboard', () => {
    const room = Object.assign(new EventEmitter(), {
      localParticipant: person('me', [pub('m0', Track.Source.Microphone, 'my-mic')]),
      remoteParticipants: new Map([
        ['ana', person('ana', [pub('m1', Track.Source.Microphone, 'ana-mic'), pub('s1', Track.Source.ScreenShareAudio, 'ana-live')])],
        ['bruno', person('bruno', [pub('m2', Track.Source.Microphone, 'bruno-mic'), pub('s2', Track.Source.ScreenShareAudio, 'bruno-live')])],
      ]),
    })
    const mix = createCallMix(room as unknown as Room, 'ana')!
    expect([...connected].sort()).toEqual(['ana-live', 'ana-mic', 'bruno-mic', 'my-mic'])

    // Bruno leaves: his mic goes.
    room.remoteParticipants.delete('bruno')
    room.emit('participantDisconnected')
    expect(connected.has('bruno-mic')).toBe(false)

    // A soundboard sound comes in while it plays, and goes when it ends.
    const el = Object.assign(new EventTarget(), { readyState: 4, captureStream: () => ({ getAudioTracks: () => [track('beep')] }) })
    ;(soundboard as unknown as { __play: (e: unknown) => void }).__play(el)
    expect(connected.has('beep')).toBe(true)
    el.dispatchEvent(new Event('ended'))
    expect(connected.has('beep')).toBe(false)

    mix.stop()
    expect(connected.size).toBe(0)
  })
})
