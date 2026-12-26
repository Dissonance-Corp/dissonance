import { useCallback, useEffect, useState } from 'react'
import { useAudioSettingsStore } from '@/stores/audioSettingsStore'

/**
 * The microphones and speakers of this computer, for "Voz & Vídeo" (native
 * `dissonance_core::audio::list_devices`). The system's own default stays the first choice
 * ("Microfone padrão"), so the entries Chromium adds for it ("default", and "communications" on
 * Windows) are left out of the list.
 */

export interface AudioDevice {
  id: string
  label: string
}

export interface AudioDeviceList {
  inputs: AudioDevice[]
  outputs: AudioDevice[]
}

const SYSTEM_ENTRIES = new Set(['default', 'communications', ''])

/** Picking where sound plays needs `setSinkId` (Chromium, Electron, Firefox 116+, Safari 17.4+). */
export function canPickOutput() {
  return typeof HTMLMediaElement !== 'undefined' && 'setSinkId' in HTMLMediaElement.prototype
}

/** The devices as the browser lists them, in its order, without the system's default entries. */
export function toDeviceList(devices: MediaDeviceInfo[], fallback: (kind: 'audioinput' | 'audiooutput', n: number) => string): AudioDeviceList {
  const pick = (kind: 'audioinput' | 'audiooutput') => {
    const seen = new Set<string>()
    return devices
      .filter((d) => d.kind === kind && !SYSTEM_ENTRIES.has(d.deviceId) && !seen.has(d.deviceId) && seen.add(d.deviceId))
      .map((d, i) => ({ id: d.deviceId, label: d.label || fallback(kind, i + 1) }))
  }
  return { inputs: pick('audioinput'), outputs: pick('audiooutput') }
}

/**
 * The list, kept up to date when a device is plugged in or out. Until the mic was allowed once,
 * a browser lists one nameless device per kind: then it asks for the mic and lists again (the
 * desktop app already allows it, so this is silent there).
 */
export function useAudioDevices(fallback: (kind: 'audioinput' | 'audiooutput', n: number) => string) {
  const [list, setList] = useState<AudioDeviceList>({ inputs: [], outputs: [] })
  const [blocked, setBlocked] = useState(false)

  const refresh = useCallback(
    async (unlock: boolean) => {
      const media = typeof navigator !== 'undefined' ? navigator.mediaDevices : undefined
      if (!media?.enumerateDevices) return
      let devices = await media.enumerateDevices()
      const nameless = devices.some((d) => d.kind === 'audioinput' && !d.label)
      if (nameless && unlock && media.getUserMedia) {
        try {
          const stream = await media.getUserMedia({ audio: true })
          stream.getTracks().forEach((t) => t.stop())
          devices = await media.enumerateDevices()
          setBlocked(false)
        } catch {
          setBlocked(true)
        }
      }
      setList(toDeviceList(devices, fallback))
    },
    [fallback]
  )

  useEffect(() => {
    let alive = true
    const media = typeof navigator !== 'undefined' ? navigator.mediaDevices : undefined
    void refresh(true).catch(() => {})
    const onChange = () => {
      if (alive) void refresh(false).catch(() => {})
    }
    media?.addEventListener?.('devicechange', onChange)
    return () => {
      alive = false
      media?.removeEventListener?.('devicechange', onChange)
    }
  }, [refresh])

  return { ...list, blocked }
}

type SinkTarget = { setSinkId?: (id: string) => Promise<void> }

/**
 * Plays `target` (an `<audio>`, or an AudioContext) on the speaker chosen in "Voz & Vídeo".
 * A speaker that was unplugged falls back to the system's default.
 */
export function applyOutputDevice(target: SinkTarget | null | undefined) {
  if (!target?.setSinkId) return
  const id = useAudioSettingsStore.getState().outputDeviceId ?? ''
  target.setSinkId(id).catch(() => {
    if (id) target.setSinkId?.('').catch(() => {})
  })
}
