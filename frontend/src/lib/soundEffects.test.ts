import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

// A fake Web Audio context: records what is fetched and played, and at what gain.
type FakeSource = { buffer: unknown; level: { gain: { value: number } } | null; onended: (() => void) | null; stop: () => void }
const played: { buffer: unknown; gain: number; source: FakeSource }[] = []
const decodeAudioData = vi.fn(async (data: ArrayBuffer) => ({
  decoded: data.byteLength,
  numberOfChannels: 1,
  sampleRate: 100,
  duration: 1,
  getChannelData: () => new Float32Array(100).fill(0.5),
}))

class FakeContext {
  state = 'running'
  currentTime = 0
  destination = {}
  decodeAudioData = decodeAudioData
  resume = vi.fn(async () => {})
  createGain() {
    return { gain: { value: 1 }, connect: vi.fn() }
  }
  createBufferSource() {
    const source: FakeSource & { connect: (l: { gain: { value: number } }) => void; start: () => void } = {
      buffer: null,
      level: null,
      onended: null,
      stop: vi.fn(),
      connect: (level) => {
        source.level = level
      },
      start: () => played.push({ buffer: source.buffer, gain: source.level!.gain.value, source }),
    }
    return source
  }
}

const fetchMock = vi.fn(async (_url: string) => ({ ok: true, arrayBuffer: async () => new ArrayBuffer(8) }))
const fetchedUrls = () => fetchMock.mock.calls.map(([url]) => url)

beforeEach(() => {
  vi.resetModules()
  played.length = 0
  decodeAudioData.mockClear()
  fetchMock.mockClear()
  vi.stubGlobal('AudioContext', FakeContext)
  vi.stubGlobal('fetch', fetchMock)
})

afterEach(() => {
  vi.unstubAllGlobals()
})

async function flush() {
  for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0))
}

async function setup(settings = {}, sounds: { id: string; url: string }[] = []) {
  const { useAudioSettingsStore } = await import('@/stores/audioSettingsStore')
  const { useSoundSettingsStore } = await import('@/stores/soundSettingsStore')
  useAudioSettingsStore.setState({ uiSounds: true })
  useSoundSettingsStore.setState({
    settings,
    sounds: sounds.map((s) => ({ ...s, name: s.id, size: 1, contentType: 'audio/mpeg', createdAt: '' })),
  })
  return { ...(await import('./soundEffects')), useAudioSettingsStore }
}

describe('playing an event', () => {
  it("plays the pack's sound for the event at the event's gain, each file fetched once", async () => {
    const { playSound } = await setup()
    playSound('personJoin')
    playSound('personJoin')
    await flush()
    expect(fetchedUrls()).toHaveLength(1)
    expect(fetchedUrls()[0]).toContain('an-ceres')
    expect(played.map((p) => p.gain)).toEqual([1, 1])
  })

  it('another pack, my volume and the event volume all apply', async () => {
    const { playSound } = await setup({ pack: 'ocean', volume: 0.5, events: { message: { volume: 0.5 } } })
    playSound('message')
    await flush()
    expect(fetchedUrls()[0]).toContain('oc-message-new-email')
    expect(played[0].gain).toBeCloseTo(0.25)
  })

  it("a sound picked for the event replaces the pack's", async () => {
    const { playSound } = await setup({ events: { mention: { sound: 'builtin:ke-glass_001' } } })
    playSound('mention')
    await flush()
    expect(fetchedUrls()[0]).toContain('ke-glass_001')
  })

  it('nothing with "Sound effects" off, an event turned off, or "sent" (off unless turned on)', async () => {
    const { playSound, useAudioSettingsStore } = await setup({ events: { dm: { enabled: false } } })
    playSound('dm')
    playSound('sent')
    useAudioSettingsStore.setState({ uiSounds: false })
    playSound('message')
    await flush()
    expect(played).toHaveLength(0)
  })

  it('a sound of mine plays from its address, brought to the app loudness', async () => {
    const { playSound } = await setup({ events: { message: { sound: 'custom:a1', volume: 0.5 } } }, [{ id: 'a1', url: '/uploads/a1.mp3' }])
    playSound('message')
    await flush()
    expect(fetchedUrls()).toEqual(['/uploads/a1.mp3'])
    // A steady 0.5 is brought to −16 dBFS (≈0.158), then the event's 0.5 applies.
    expect(played[0].gain).toBeCloseTo(0.5 * (10 ** (-16 / 20) / 0.5))
  })

  it('a sound of mine that is gone falls back to the pack', async () => {
    const { playSound } = await setup({ events: { message: { sound: 'custom:gone' } } })
    playSound('message')
    await flush()
    expect(fetchedUrls()[0]).toContain('syn-message')
  })

  it('the play key plays an event even when it is off', async () => {
    const { previewEvent } = await setup({ events: { sent: { enabled: false } } })
    previewEvent('sent')
    await flush()
    expect(played).toHaveLength(1)
  })
})

describe('levelFor', () => {
  const buffer = (value: number) => ({ numberOfChannels: 1, sampleRate: 100, getChannelData: () => new Float32Array(100).fill(value) })

  it('brings quiet and loud files to the same level, without boosting noise forever', async () => {
    const { levelFor } = await setup()
    expect(levelFor(buffer(0.5)) * 0.5).toBeCloseTo(10 ** (-16 / 20))
    expect(levelFor(buffer(0.01))).toBe(8)
    expect(levelFor(buffer(0))).toBe(1)
  })
})

describe('loopSound', () => {
  it('plays the sound again after it ends and a gap, until stopped', async () => {
    const { loopSound } = await setup()
    const stop = loopSound('ring', 50)
    await flush()
    expect(played).toHaveLength(1)
    played[0].source.onended?.()
    await new Promise((resolve) => setTimeout(resolve, 70))
    await flush()
    expect(played).toHaveLength(2)
    stop()
    expect(played[1].source.stop).toHaveBeenCalled()
    played[1].source.onended?.()
    await new Promise((resolve) => setTimeout(resolve, 70))
    await flush()
    expect(played).toHaveLength(2)
  })
})
