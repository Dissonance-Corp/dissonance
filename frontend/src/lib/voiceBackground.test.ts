import { describe, expect, it, vi } from 'vitest'
import { startVoiceService, stopVoiceService } from './voiceBackground'

function appWin(platform = 'android', voiceCall: unknown = undefined) {
  const plugin = voiceCall ?? {
    start: vi.fn().mockResolvedValue(undefined),
    stop: vi.fn().mockResolvedValue(undefined),
  }
  const win = {
    Capacitor: { isNativePlatform: () => true, getPlatform: () => platform, Plugins: { VoiceCall: plugin } },
  }
  return { win, plugin: plugin as { start: ReturnType<typeof vi.fn>; stop: ReturnType<typeof vi.fn> } }
}

describe('voice background service', () => {
  it('starts the service with the channel name and stops it', () => {
    const t = appWin()
    startVoiceService('geral', t.win)
    expect(t.plugin.start).toHaveBeenCalledWith({ channelName: 'geral' })

    stopVoiceService(t.win)
    expect(t.plugin.stop).toHaveBeenCalledTimes(1)
  })

  it('does nothing in the browser, on iOS, or in an app without the plugin', () => {
    expect(() => startVoiceService('geral', {})).not.toThrow()
    expect(() => stopVoiceService({})).not.toThrow()

    const ios = appWin('ios')
    startVoiceService('geral', ios.win)
    expect(ios.plugin.start).not.toHaveBeenCalled()

    const old = { Capacitor: { isNativePlatform: () => true, getPlatform: () => 'android', Plugins: {} } }
    expect(() => startVoiceService('geral', old)).not.toThrow()
  })

  it('never lets a native failure break the call', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const t = appWin('android', {
      start: vi.fn().mockRejectedValue(new Error('not allowed')),
      stop: vi.fn().mockRejectedValue(new Error('nope')),
    })

    expect(() => startVoiceService('geral', t.win)).not.toThrow()
    expect(() => stopVoiceService(t.win)).not.toThrow()
    await vi.waitFor(() => expect(warn).toHaveBeenCalledTimes(2))
    warn.mockRestore()
  })
})
