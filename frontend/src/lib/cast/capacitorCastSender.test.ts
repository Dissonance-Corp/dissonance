import { describe, expect, it, vi } from 'vitest'
import { CapacitorCastSender, nativeCastPlugin, type CastPlugin } from './capacitorCastSender'
import { canTryCast } from './index'
import { CastError } from './types'

type Raw = Parameters<Parameters<CastPlugin['addListener']>[1]>[0]

/** A stand-in for the app's `Cast` plugin (CastPlugin.java). */
function fakePlugin(initial: Raw = { status: 'ready' }) {
  let listener: ((state: Raw) => void) | null = null
  let state: Raw = initial
  const plugin = {
    available: true,
    initialize: vi.fn(async (_o: { applicationId: string }) => ({ available: plugin.available })),
    getState: vi.fn(async () => state),
    requestSession: vi.fn(async (): Promise<Raw> => {
      state = { status: 'connected', deviceName: 'Sala da TV', volume: 0.5, muted: false, resumed: false }
      return state
    }),
    sendScreenCast: vi.fn(async (_o: { launchToken: string }) => ({})),
    setVolume: vi.fn(async (_o: { level: number }) => ({})),
    setMuted: vi.fn(async (_o: { muted: boolean }) => ({})),
    endSession: vi.fn(async (_o: { stopCasting: boolean }) => ({})),
    addListener: vi.fn((_e: 'state', cb: (s: Raw) => void) => {
      listener = cb
      return { remove: vi.fn() }
    }),
    emit(next: Raw) {
      state = next
      listener?.(next)
    },
  }
  return plugin
}

function rejection(code: string) {
  return Object.assign(new Error(code), { code })
}

describe('nativeCastPlugin / canTryCast', () => {
  const android = (plugins: object) => ({
    Capacitor: { isNativePlatform: () => true, getPlatform: () => 'android', Plugins: plugins },
  })

  it('finds the plugin only inside the Android app', () => {
    const cast = fakePlugin()
    expect(nativeCastPlugin(android({ Cast: cast }))).toBe(cast)
    expect(nativeCastPlugin(android({}))).toBeNull()
    expect(nativeCastPlugin({})).toBeNull()
    expect(nativeCastPlugin({ Capacitor: { isNativePlatform: () => true, getPlatform: () => 'ios', Plugins: { Cast: cast } } })).toBeNull()
  })

  it('offers casting in the Android app with the plugin, never in one built before it', () => {
    const ua = 'Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 Chrome/130.0 Mobile Safari/537.36'
    expect(canTryCast(android({ Cast: fakePlugin() }), ua)).toBe(true)
    expect(canTryCast(android({}), ua)).toBe(false)
  })

  it('still offers the Web Sender in Chrome', () => {
    expect(canTryCast({}, 'Mozilla/5.0 (Windows NT 10.0) Chrome/130.0 Safari/537.36')).toBe(true)
    expect(canTryCast({}, 'Mozilla/5.0 (Macintosh) Version/17.0 Safari/605.1.15')).toBe(false)
  })
})

describe('CapacitorCastSender', () => {
  it('starts the plugin with the application id and reads its state', async () => {
    const plugin = fakePlugin({ status: 'no_devices' })
    const sender = new CapacitorCastSender(plugin)

    expect(await sender.initialize('ABC12345')).toBe(true)
    expect(plugin.initialize).toHaveBeenCalledWith({ applicationId: 'ABC12345' })
    expect(sender.getState().status).toBe('no_devices')

    // Safe to call again: one start.
    expect(await sender.initialize('ABC12345')).toBe(true)
    expect(plugin.initialize).toHaveBeenCalledTimes(1)
  })

  it('is unavailable without Google Play Services (the plugin says so) or when it throws', async () => {
    const plugin = fakePlugin()
    plugin.available = false
    expect(await new CapacitorCastSender(plugin).initialize('ABC12345')).toBe(false)

    const broken = fakePlugin()
    broken.initialize.mockRejectedValueOnce(new Error('boom'))
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    expect(await new CapacitorCastSender(broken).initialize('ABC12345')).toBe(false)
  })

  it('follows the state events, and drops what is not trustworthy', async () => {
    const plugin = fakePlugin()
    const sender = new CapacitorCastSender(plugin)
    await sender.initialize('ABC12345')
    const seen: string[] = []
    sender.subscribe((s) => seen.push(s.status))

    plugin.emit({ status: 'connected', deviceName: 'Sala', volume: 0.3, muted: true, resumed: true })
    expect(sender.getState()).toEqual({ status: 'connected', deviceName: 'Sala', volume: 0.3, muted: true, resumed: true })

    plugin.emit({ status: 'whatever' })
    expect(sender.getState()).toEqual({ status: 'unavailable', deviceName: null, volume: null, muted: null, resumed: false })

    // Name and volume only mean something while connected.
    plugin.emit({ status: 'ready', deviceName: 'Sala', volume: 1 })
    expect(sender.getState()).toMatchObject({ status: 'ready', deviceName: null, volume: null })
    expect(seen).toEqual(['connected', 'unavailable', 'ready'])
  })

  it('opens the picker and resolves once a TV is connected', async () => {
    const plugin = fakePlugin()
    const sender = new CapacitorCastSender(plugin)
    await sender.initialize('ABC12345')

    const state = await sender.requestSession()
    expect(state).toMatchObject({ status: 'connected', deviceName: 'Sala da TV', volume: 0.5, muted: false })
  })

  it('turns the plugin codes into CastError codes', async () => {
    const plugin = fakePlugin()
    const sender = new CapacitorCastSender(plugin)
    await sender.initialize('ABC12345')

    plugin.requestSession.mockRejectedValueOnce(rejection('cancelled'))
    await expect(sender.requestSession()).rejects.toMatchObject({ code: 'cancelled' })

    plugin.sendScreenCast.mockRejectedValueOnce(rejection('no_session'))
    await expect(sender.sendScreenCast('t')).rejects.toMatchObject({ code: 'no_session' })

    plugin.setVolume.mockRejectedValueOnce(rejection('something new'))
    const error = await sender.setVolume(0.5).catch((e: unknown) => e)
    expect(error).toBeInstanceOf(CastError)
    expect(error).toMatchObject({ code: 'failed' })
  })

  it('a picker that resolves without a connection is a failure, not a success', async () => {
    const plugin = fakePlugin()
    plugin.requestSession.mockResolvedValueOnce({ status: 'ready' })
    const sender = new CapacitorCastSender(plugin)
    await sender.initialize('ABC12345')
    await expect(sender.requestSession()).rejects.toMatchObject({ code: 'failed' })
  })

  it('hands the plugin only the launch token, and clamps the volume', async () => {
    const plugin = fakePlugin()
    const sender = new CapacitorCastSender(plugin)
    await sender.initialize('ABC12345')

    await sender.sendScreenCast('launch-token')
    expect(plugin.sendScreenCast).toHaveBeenCalledWith({ launchToken: 'launch-token' })

    await sender.setVolume(3)
    expect(plugin.setVolume).toHaveBeenCalledWith({ level: 1 })
    await sender.setMuted(true)
    expect(plugin.setMuted).toHaveBeenCalledWith({ muted: true })
  })

  it('ends the session without throwing, even when the plugin fails', async () => {
    const plugin = fakePlugin()
    plugin.endSession.mockRejectedValueOnce(new Error('gone'))
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const sender = new CapacitorCastSender(plugin)

    sender.endSession(true)
    expect(plugin.endSession).toHaveBeenCalledWith({ stopCasting: true })
    await vi.waitFor(() => expect(warn).toHaveBeenCalled())
  })
})
