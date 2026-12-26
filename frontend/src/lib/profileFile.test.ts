import { beforeEach, describe, expect, it, vi } from 'vitest'

const api = vi.hoisted(() => ({ fetch: vi.fn() }))
vi.mock('@/hooks/useServers', () => ({ apiFetch: api.fetch }))
vi.mock('@/i18n', () => ({ chooseLanguage: vi.fn(), default: { t: (key: string) => key } }))

import { applyProfile, buildProfile, parseProfile, profileSections, type ProfileFile } from './profileFile'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'
import { useSoundSettingsStore } from '@/stores/soundSettingsStore'
import { useThemeStore } from '@/stores/themeStore'
import { useLiveStore } from '@/stores/liveStore'
import { useVoiceVolumeStore } from '@/stores/voiceVolumeStore'
import { chooseLanguage } from '@/i18n'
import { EMPTY_VIEW, type OwnSound } from '@/lib/sounds/types'

const limits = EMPTY_VIEW.limits
const own = (id: string, name = 'meu'): OwnSound => ({ id, name, url: `/uploads/${id}.mp3`, size: 4, contentType: 'audio/mpeg', createdAt: '' })

/** The account, as far as these tests go: an upload makes sound `b2`; settings are saved as sent. */
function fakeAccount({ uploadFails = false } = {}) {
  api.fetch.mockImplementation(async (_path: string, init?: RequestInit) => {
    if (init?.method === 'POST') {
      if (uploadFails) throw new Error('not_audio')
      return { settings: {}, sounds: [own('b2')], limits, sound: own('b2') }
    }
    if (init?.method === 'PUT') {
      return { settings: JSON.parse(String(init.body)).settings, sounds: useSoundSettingsStore.getState().sounds, limits }
    }
    return { settings: {}, sounds: [], limits }
  })
}

beforeEach(() => {
  api.fetch.mockReset()
  fakeAccount()
  useAudioSettingsStore.setState({ cueVolumes: {}, customCues: {}, uiSounds: true, noiseSuppressionMode: 'ai' })
  useSoundSettingsStore.setState({ ...EMPTY_VIEW })
  useVoiceVolumeStore.setState({ volumes: {}, liveVolumes: {}, silenced: {} })
  vi.mocked(chooseLanguage).mockClear()
  vi.unstubAllGlobals()
})

describe('profile file', () => {
  it('carries my settings, theme and sounds to another account', async () => {
    useThemeStore.getState().putCustom({
      id: 't1', name: 'Aurora', base: 'dark', colors: { accent: '#0E0F11' }, radius: 12, overrides: [],
      published: false, uses: 0, mine: true,
    })
    useThemeStore.getState().setTheme('custom:t1')
    useAudioSettingsStore.getState().update({ noiseSuppressionMode: 'browser' })
    useSoundSettingsStore.setState({
      settings: { pack: 'ocean', events: { message: { sound: 'custom:a1', volume: 0.5 }, sent: { enabled: true } } },
      sounds: [own('a1')],
    })
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, arrayBuffer: async () => new Uint8Array([7, 2, 3, 4]).buffer })))
    useVoiceVolumeStore.getState().replaceVolumes({ bruno: 50 }, {})
    useLiveStore.getState().updateSettings({ fps: 15 })

    const file = JSON.parse(JSON.stringify(await buildProfile())) as ProfileFile
    expect(file.app).toBe('web')
    expect(file.voice?.noiseMode).toBe('standard')
    expect(file.voice?.userVolumes).toEqual({ bruno: 0.5 })
    expect(file.sounds?.settings).toEqual({ pack: 'ocean', events: { message: { sound: 'custom:a1', volume: 0.5 }, sent: { enabled: true } } })
    expect(file.sounds?.custom).toEqual({ a1: { name: 'meu', data: btoa('\u0007\u0002\u0003\u0004') } })

    // Another account: nothing of mine there.
    useThemeStore.setState({ customThemes: {} })
    useThemeStore.getState().setTheme('dark')
    useAudioSettingsStore.setState({ noiseSuppressionMode: 'ai' })
    useSoundSettingsStore.setState({ ...EMPTY_VIEW })
    useVoiceVolumeStore.setState({ volumes: {}, liveVolumes: {} })
    useLiveStore.getState().updateSettings({ fps: 30 })

    expect(await applyProfile(file)).toEqual({ failedSounds: 0 })
    expect(useThemeStore.getState().theme).toBe('custom:t1')
    expect(useThemeStore.getState().customThemes.t1).toMatchObject({ name: 'Aurora', mine: false })
    expect(useAudioSettingsStore.getState()).toMatchObject({ noiseSuppressionMode: 'browser' })
    // The sound went up again (as b2) and the event follows it.
    expect(api.fetch).toHaveBeenCalledWith('/api/me/sounds', expect.objectContaining({ method: 'POST' }))
    expect(useSoundSettingsStore.getState().settings).toEqual({
      pack: 'ocean',
      events: { message: { sound: 'custom:b2', volume: 0.5 }, sent: { enabled: true } },
    })
    expect(useVoiceVolumeStore.getState().volumes).toEqual({ bruno: 50 })
    expect(useLiveStore.getState().fps).toBe(15)
  })

  it('reads a file from before (a volume and a sound per group), and from the desktop app', async () => {
    fakeAccount({ uploadFails: true })
    const desktop = JSON.stringify({
      format: 'dissonance-profile', version: 1, app: 'desktop',
      appearance: { theme: 'ocean', fontScale: 1.2, accent: '#0E0F11', density: 'compact', language: 'en' },
      sounds: { uiSounds: false, cueVolumes: { message: 0.3, bogus: 9 }, custom: { leave: { name: 'leave.wav', data: btoa('\u0000bad') } } },
      voice: { noiseMode: 'off', userVolumes: { carla: 1.6 } },
      live: { screenQuality: '1080p', fps: 60, hint: 'detail', drawPolicy: 'laser', drawFade: 10, drawOverlay: false, audio: true },
      desktop: { pttReleaseMs: 300 },
    })
    const p = parseProfile(desktop)
    if (typeof p === 'string') throw new Error(p)
    expect(profileSections(p)).toEqual(['appearance', 'sounds', 'voice', 'live'])

    const { failedSounds } = await applyProfile(p)
    // A sound the account refused: counted, and those events keep the pack's.
    expect(failedSounds).toBe(1)
    expect(useThemeStore.getState().theme).toBe('ocean')
    expect(useThemeStore.getState().fontScale).toBeCloseTo(1.2)
    expect(chooseLanguage).toHaveBeenCalledWith('en')
    expect(useAudioSettingsStore.getState()).toMatchObject({ uiSounds: false, noiseSuppressionMode: 'off' })
    // The old "messages" group covered every kind of message.
    expect(useSoundSettingsStore.getState().settings.events).toEqual({
      message: { volume: 0.3 },
      dm: { volume: 0.3 },
      mention: { volume: 0.3 },
      reply: { volume: 0.3 },
    })
    // 160% there is the most the web has here.
    expect(useVoiceVolumeStore.getState().volumes).toEqual({ carla: 100 })
    // The web shares at 30 fps at most: the desktop's 60 comes in as 30.
    expect(useLiveStore.getState()).toMatchObject({ fps: 30, hint: 'detail', drawPolicy: 'laser', drawFade: 10, drawOverlay: false })
  })

  it('leaves out events and values it does not know', async () => {
    const p = parseProfile(
      JSON.stringify({
        format: 'dissonance-profile',
        version: 1,
        sounds: {
          settings: {
            pack: 'minimal',
            volume: 7,
            events: { mention: { volume: 0.2, sound: 'https://evil.example/x.mp3', enabled: 'yes' }, bogus: { volume: 1 } },
          },
        },
      })
    )
    if (typeof p === 'string') throw new Error(p)
    await applyProfile(p)
    expect(useSoundSettingsStore.getState().settings).toEqual({ pack: 'minimal', volume: 1, events: { mention: { volume: 0.2 } } })
  })

  it('refuses what is not a profile', () => {
    expect(parseProfile('not json')).toBe('notAProfile')
    expect(parseProfile(JSON.stringify({ format: 'other', version: 1 }))).toBe('notAProfile')
    expect(parseProfile(JSON.stringify({ format: 'dissonance-profile' }))).toBe('notAProfile')
  })
})
