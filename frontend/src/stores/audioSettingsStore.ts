import { create } from 'zustand'

/**
 * Microphone processing chosen in "Voz & Vídeo", kept in this browser.
 * The browser filters apply when the mic is captured; the AI noise suppression
 * (GTCRN, RNNoise as fallback) and the sensitivity (noise gate) run in `lib/noiseGate`.
 */

/**
 * - `ai`: GTCRN (RNNoise as fallback), removes keyboard and mouse clicks, barking and fans even while you talk;
 * - `browser`: the browser's own suppression, only steady noise;
 * - `off`: nothing.
 */
export type NoiseSuppressionMode = 'ai' | 'browser' | 'off'

export interface AudioSettings {
  noiseSuppressionMode: NoiseSuppressionMode
  echoCancellation: boolean
  autoGainControl: boolean
  /** Let the gate follow the room's background noise instead of a fixed threshold. */
  autoSensitivity: boolean
  /** Manual gate threshold in dBFS, -100 (always open) to 0. */
  sensitivityDb: number
  /** How loud soundboard sounds play for me, 0..1. */
  soundboardVolume: number
  /** Show my voice as a live audio track behind the room name in the voice panel. */
  showVoiceWave: boolean
  /** Blur what is behind me on the camera (Chromium only). */
  cameraBlur: boolean
  /** The app's sounds play on this device (which ones, and how: `soundSettingsStore`, in the account). */
  uiSounds: boolean
  /**
   * Old, per browser: each group of cues' volume, and the groups playing a file of the user's
   * (kept in IndexedDB). Moved to the account once, then emptied (`lib/sounds/legacy`).
   */
  cueVolumes: Partial<Record<string, number>>
  customCues: Partial<Record<string, string>>
  /** The microphone chosen in "Voz & Vídeo"; null = the system's default. */
  inputDeviceId: string | null
  /** Where calls, the soundboard and the cues play; null = the system's default. */
  outputDeviceId: string | null
}

interface AudioSettingsState extends AudioSettings {
  update: (patch: Partial<AudioSettings>) => void
}

const STORAGE_KEY = 'dissonance-audio-settings'

export const DEFAULT_AUDIO_SETTINGS: AudioSettings = {
  noiseSuppressionMode: 'ai',
  echoCancellation: true,
  autoGainControl: true,
  autoSensitivity: true,
  sensitivityDb: -50,
  soundboardVolume: 0.7,
  showVoiceWave: true,
  cameraBlur: false,
  uiSounds: true,
  cueVolumes: {},
  customCues: {},
  inputDeviceId: null,
  outputDeviceId: null,
}

function load(): AudioSettings {
  try {
    const { noiseSuppression, ...saved } = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}')
    // Before the AI mode, suppression was an on/off switch: keep "off" for whoever turned it off.
    if (noiseSuppression === false && !saved.noiseSuppressionMode) saved.noiseSuppressionMode = 'off'
    return { ...DEFAULT_AUDIO_SETTINGS, ...saved }
  } catch {
    return DEFAULT_AUDIO_SETTINGS
  }
}

export const useAudioSettingsStore = create<AudioSettingsState>((set, get) => ({
  ...load(),
  update: (patch) => {
    set(patch)
    const { update: _update, ...settings } = { ...get() }
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(settings))
    } catch {
      // Private mode or full storage: the setting still applies for this session.
    }
  },
}))

/**
 * Capture options for the microphone, from the current settings (and the chosen mic). The
 * browser's suppression stays off in AI mode: running both degrades the voice.
 */
export function micCaptureOptions() {
  const { noiseSuppressionMode, echoCancellation, autoGainControl, inputDeviceId } = useAudioSettingsStore.getState()
  const options = { noiseSuppression: noiseSuppressionMode === 'browser', echoCancellation, autoGainControl }
  // Asked for, not demanded: an unplugged mic falls back to the system's default.
  return inputDeviceId ? { ...options, deviceId: inputDeviceId } : options
}
