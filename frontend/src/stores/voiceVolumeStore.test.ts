import { describe, it, expect, beforeEach } from 'vitest'
import { useVoiceVolumeStore, liveVolumeOf, livePlaybackVolume, playbackVolume, focusLiveAudio, liveOutOfFocus } from './voiceVolumeStore'

function audio(participant: string, source: string) {
  const el = document.createElement('audio')
  el.dataset.participantId = participant
  el.dataset.trackSource = source
  document.body.appendChild(el)
  return el
}

describe('live sound volume ("Som da transmissão")', () => {
  beforeEach(() => {
    document.body.innerHTML = ''
    localStorage.clear()
    useVoiceVolumeStore.setState({ volumes: {}, silenced: {}, liveVolumes: {} })
  })

  it('starts at 100% and is kept per person', () => {
    expect(liveVolumeOf('ana')).toBe(100)

    useVoiceVolumeStore.getState().setLiveVolume('Ana', 30)

    expect(liveVolumeOf('ana')).toBe(30)
    expect(livePlaybackVolume('ANA')).toBeCloseTo(0.3)
    expect(liveVolumeOf('bruno')).toBe(100)
    expect(JSON.parse(localStorage.getItem('dissonance-voice-volumes')!).liveVolumes).toEqual({ ana: 30 })
  })

  it("changes the sound of that person's live that is already playing, not their microphone", () => {
    const live = audio('ana', 'screen_share_audio')
    const mic = audio('ana', 'microphone')
    const otherLive = audio('carla', 'screen_share_audio')

    useVoiceVolumeStore.getState().setLiveVolume('ana', 40)

    expect(live.volume).toBeCloseTo(0.4)
    expect(mic.volume).toBeCloseTo(playbackVolume('ana'))
    expect(mic.volume).toBe(1)
    expect(otherLive.volume).toBe(1)
  })

  it("a person's own volume does not touch their live", () => {
    const live = audio('ana', 'screen_share_audio')
    useVoiceVolumeStore.getState().setLiveVolume('ana', 50)

    useVoiceVolumeStore.getState().setVolume('ana', 10)

    expect(live.volume).toBeCloseTo(0.5)
  })
})

// Last: the focus lives for the whole page, not per test.
describe('watching several lives', () => {
  beforeEach(() => {
    document.body.innerHTML = ''
    useVoiceVolumeStore.setState({ volumes: {}, silenced: {}, liveVolumes: {} })
  })

  it('plays only the live in focus, and follows the focus', () => {
    const ana = audio('ana', 'screen_share_audio')
    const carla = audio('carla', 'screen_share_audio')
    const mic = audio('bruno', 'microphone')

    focusLiveAudio('ana')
    expect(ana.volume).toBe(1)
    expect(carla.volume).toBe(0)
    expect(mic.volume).toBe(1)

    focusLiveAudio('carla')
    expect(ana.volume).toBe(0)
    expect(carla.volume).toBe(1)

    // Nothing on the stage (the grid): the one heard last keeps playing.
    focusLiveAudio(null)
    expect(carla.volume).toBe(1)
    expect(ana.volume).toBe(0)
  })

  it('plays a single live, and every live when the focus is not playing', () => {
    expect(liveOutOfFocus('ana', ['ana'], 'carla')).toBe(false)
    expect(liveOutOfFocus('ana', ['ana', 'bruno'], 'carla')).toBe(false)
    expect(liveOutOfFocus('ana', ['ana', 'bruno'], null)).toBe(false)
    expect(liveOutOfFocus('ana', ['ana', 'bruno'], 'bruno')).toBe(true)
  })
})
