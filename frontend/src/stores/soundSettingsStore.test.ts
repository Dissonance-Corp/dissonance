import 'fake-indexeddb/auto'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const api = vi.hoisted(() => ({ fetch: vi.fn() }))
vi.mock('@/hooks/useServers', () => ({ apiFetch: api.fetch }))
vi.mock('@/i18n', () => ({ default: { t: (key: string) => key } }))

import { useSoundSettingsStore } from './soundSettingsStore'
import { useAudioSettingsStore } from './audioSettingsStore'
import { EMPTY_VIEW, type OwnSound, type SoundsView } from '@/lib/sounds/types'

const limits = EMPTY_VIEW.limits
const own = (id: string): OwnSound => ({ id, name: id, url: `/uploads/${id}.mp3`, size: 4, contentType: 'audio/mpeg', createdAt: '' })

/** Saves a file the old way: IndexedDB `dissonance-sounds`, store `cues`, keyed by group. */
async function keepOldFile(group: string, bytes: number[]) {
  await new Promise<void>((resolve, reject) => {
    const req = indexedDB.open('dissonance-sounds', 1)
    req.onupgradeneeded = () => req.result.createObjectStore('cues')
    req.onsuccess = () => {
      const tx = req.result.transaction('cues', 'readwrite')
      tx.objectStore('cues').put(new Uint8Array(bytes).buffer, group)
      tx.oncomplete = () => {
        req.result.close()
        resolve()
      }
      tx.onerror = () => reject(tx.error)
    }
  })
}

beforeEach(() => {
  api.fetch.mockReset()
  useSoundSettingsStore.setState({ ...EMPTY_VIEW, loaded: false })
  useAudioSettingsStore.setState({ cueVolumes: {}, customCues: {} })
  localStorage.clear()
})

afterEach(() => {
  vi.useRealTimers()
})

describe('sound settings in the account', () => {
  it('a change shows at once and is saved once, a moment later', async () => {
    vi.useFakeTimers()
    api.fetch.mockImplementation(async (_p: string, init: RequestInit) => ({
      settings: JSON.parse(String(init.body)).settings,
      sounds: [],
      limits,
    }))
    const store = useSoundSettingsStore.getState()
    store.setPack('ocean')
    store.setEvent('mention', { volume: 0.4 })
    store.setEvent('sent', { enabled: true })
    expect(useSoundSettingsStore.getState().settings).toEqual({
      pack: 'ocean',
      events: { mention: { volume: 0.4 }, sent: { enabled: true } },
    })
    expect(api.fetch).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(500)
    expect(api.fetch).toHaveBeenCalledTimes(1)
    expect(api.fetch).toHaveBeenCalledWith('/api/me/sounds/settings', expect.objectContaining({ method: 'PUT' }))
  })

  it('putting an event back as the pack has it drops it', () => {
    vi.useFakeTimers()
    api.fetch.mockResolvedValue({ settings: {}, sounds: [], limits })
    useSoundSettingsStore.setState({ settings: { events: { dm: { volume: 0.2 } } } })
    useSoundSettingsStore.getState().setEvent('dm', null)
    expect(useSoundSettingsStore.getState().settings).toEqual({})
  })

  it('another device changed them: they apply here and stay for the next start', () => {
    const view: SoundsView = { settings: { pack: 'material' }, sounds: [own('a1')], limits }
    useSoundSettingsStore.getState().apply(view)
    expect(useSoundSettingsStore.getState()).toMatchObject({ settings: { pack: 'material' }, loaded: true })
    expect(JSON.parse(localStorage.getItem('dissonance-app-sounds')!)).toMatchObject({ settings: { pack: 'material' } })
  })

  it("an upload the account refuses says why", async () => {
    api.fetch.mockRejectedValueOnce(new Error('not_audio')).mockRejectedValueOnce(new Error('HTTP 500'))
    expect(await useSoundSettingsStore.getState().upload(new Blob(['x']), 'x')).toEqual({ problem: 'not_audio' })
    expect(await useSoundSettingsStore.getState().upload(new Blob(['x']), 'x')).toEqual({ problem: 'upload_failed' })
  })
})

describe('moving the old per-browser settings to the account', () => {
  it('volumes and files go to the account once, then are cleared here', async () => {
    await keepOldFile('message', [1, 2, 3])
    useAudioSettingsStore.setState({ cueVolumes: { join: 0.5, controls: 1 }, customCues: { message: 'sino.mp3' } })
    const puts: unknown[] = []
    api.fetch.mockImplementation(async (_path: string, init?: RequestInit) => {
      if (init?.method === 'POST') return { settings: {}, sounds: [own('b2')], limits, sound: own('b2') }
      if (init?.method === 'PUT') {
        const { settings } = JSON.parse(String(init.body))
        puts.push(settings)
        return { settings, sounds: [own('b2')], limits }
      }
      return { settings: {}, sounds: [], limits }
    })

    await useSoundSettingsStore.getState().load()

    const upload = api.fetch.mock.calls.find(([, init]) => init?.method === 'POST')
    expect((upload![1].body as FormData).get('name')).toBe('sino')
    expect(puts).toEqual([
      {
        events: {
          voiceJoin: { volume: 0.5 },
          personJoin: { volume: 0.5 },
          message: { sound: 'custom:b2' },
          dm: { sound: 'custom:b2' },
          mention: { sound: 'custom:b2' },
          reply: { sound: 'custom:b2' },
        },
      },
    ])
    expect(useAudioSettingsStore.getState()).toMatchObject({ cueVolumes: {}, customCues: {} })

    // Next start: nothing left to move.
    api.fetch.mockClear()
    await useSoundSettingsStore.getState().load()
    expect(api.fetch).toHaveBeenCalledTimes(1)
  })

  it('an account that already has settings keeps them; the old ones are just cleared', async () => {
    useAudioSettingsStore.setState({ cueVolumes: { join: 0.5 } })
    api.fetch.mockResolvedValue({ settings: { pack: 'ocean' }, sounds: [], limits })
    await useSoundSettingsStore.getState().load()
    expect(api.fetch).toHaveBeenCalledTimes(1)
    expect(useSoundSettingsStore.getState().settings).toEqual({ pack: 'ocean' })
    expect(useAudioSettingsStore.getState().cueVolumes).toEqual({})
  })
})
