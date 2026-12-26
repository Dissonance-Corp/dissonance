import { describe, expect, it } from 'vitest'
import { toDeviceList } from './audioDevices'

const device = (kind: MediaDeviceKind, deviceId: string, label = '') => ({ kind, deviceId, label, groupId: '' }) as MediaDeviceInfo
const fallback = (kind: 'audioinput' | 'audiooutput', n: number) => `${kind === 'audioinput' ? 'Mic' : 'Out'} ${n}`

describe('toDeviceList', () => {
  it('lists every microphone and speaker, without the system default entries', () => {
    const list = toDeviceList(
      [
        device('audioinput', 'default', 'Default - USB Mic'),
        device('audioinput', 'communications', 'Communications - USB Mic'),
        device('audioinput', 'a1', 'USB Mic'),
        device('audioinput', 'a2', 'Headset Mic'),
        device('audiooutput', 'default', 'Default - Speakers'),
        device('audiooutput', 'o1', 'Speakers'),
        device('audiooutput', 'o2', 'Headset'),
        device('videoinput', 'v1', 'Camera'),
      ],
      fallback
    )
    expect(list.inputs).toEqual([
      { id: 'a1', label: 'USB Mic' },
      { id: 'a2', label: 'Headset Mic' },
    ])
    expect(list.outputs).toEqual([
      { id: 'o1', label: 'Speakers' },
      { id: 'o2', label: 'Headset' },
    ])
  })

  it('names a device the browser keeps nameless, and drops repeats', () => {
    const list = toDeviceList([device('audioinput', 'a1'), device('audioinput', 'a1'), device('audioinput', 'a2')], fallback)
    expect(list.inputs).toEqual([
      { id: 'a1', label: 'Mic 1' },
      { id: 'a2', label: 'Mic 2' },
    ])
  })
})
