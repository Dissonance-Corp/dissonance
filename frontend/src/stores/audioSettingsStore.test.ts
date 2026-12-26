import { describe, it, expect, vi } from 'vitest'
import { micCaptureOptions, useAudioSettingsStore } from './audioSettingsStore'

describe('audioSettingsStore', () => {
  it('starts with AI suppression (browser suppression off) and automatic sensitivity', () => {
    expect(useAudioSettingsStore.getState().noiseSuppressionMode).toBe('ai')
    expect(micCaptureOptions()).toEqual({ noiseSuppression: false, echoCancellation: true, autoGainControl: true })
    expect(useAudioSettingsStore.getState().autoSensitivity).toBe(true)
  })

  it('saves changes in this browser and feeds the mic capture options', () => {
    useAudioSettingsStore.getState().update({ noiseSuppressionMode: 'browser', sensitivityDb: -35 })

    expect(micCaptureOptions().noiseSuppression).toBe(true)
    expect(JSON.parse(localStorage.getItem('dissonance-audio-settings')!)).toMatchObject({
      noiseSuppressionMode: 'browser',
      sensitivityDb: -35,
    })
  })

  it('keeps suppression off for whoever turned the old switch off', async () => {
    localStorage.setItem('dissonance-audio-settings', JSON.stringify({ noiseSuppression: false }))
    vi.resetModules()
    const fresh = await import('./audioSettingsStore')
    expect(fresh.useAudioSettingsStore.getState().noiseSuppressionMode).toBe('off')
  })
})
