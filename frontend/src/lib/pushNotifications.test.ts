import { afterEach, describe, expect, it, vi } from 'vitest'
import { isPushAvailable, pathFromAction, startPush, stopPush, watchAppActive } from './pushNotifications'

afterEach(() => {
  vi.unstubAllGlobals()
  localStorage.clear()
})

describe('pathFromAction', () => {
  it('accepts the app paths the server sends', () => {
    expect(pathFromAction({ notification: { data: { url: '/app/dm/abc-123' } } })).toBe('/app/dm/abc-123')
    expect(pathFromAction({ notification: { data: { url: '/app/servers/s1/channels/c1' } } })).toBe(
      '/app/servers/s1/channels/c1',
    )
  })

  it('ignores anything that is not an internal app path', () => {
    expect(pathFromAction({})).toBeNull()
    expect(pathFromAction({ notification: { data: {} } })).toBeNull()
    expect(pathFromAction({ notification: { data: { url: 'https://evil.example/app/x' } } })).toBeNull()
    expect(pathFromAction({ notification: { data: { url: '//evil.example' } } })).toBeNull()
    expect(pathFromAction({ notification: { data: { url: '/other/path' } } })).toBeNull()
    expect(pathFromAction({ notification: { data: { url: '/app/../admin?x=1' } } })).toBeNull()
    expect(pathFromAction({ notification: { data: { url: 42 } } })).toBeNull()
  })
})

function setup(permission: string, requested = 'granted', build: string | null = '2') {
  const listeners: Record<string, (p: never) => void> = {}
  const remove = vi.fn().mockResolvedValue(undefined)
  const push = {
    checkPermissions: vi.fn().mockResolvedValue({ receive: permission }),
    requestPermissions: vi.fn().mockResolvedValue({ receive: requested }),
    register: vi.fn().mockResolvedValue(undefined),
    addListener: vi.fn(async (event: string, cb: (p: never) => void) => {
      listeners[event] = cb
      return { remove }
    }),
  }
  // `build` é o versionCode do APK; null simula um app sem o plugin App.
  const app = build === null ? undefined : { getInfo: async () => ({ build }) }
  const win = {
    Capacitor: {
      isNativePlatform: () => true,
      getPlatform: () => 'android',
      Plugins: { PushNotifications: push, App: app },
    },
    localStorage,
  } as unknown as Window
  return { win, push, listeners, remove }
}

describe('isPushAvailable', () => {
  it('is only true in the Android app with the plugin', () => {
    expect(isPushAvailable({})).toBe(false)
    expect(isPushAvailable({ Capacitor: { isNativePlatform: () => true, getPlatform: () => 'ios', Plugins: {} } })).toBe(false)
    expect(isPushAvailable(setup('granted').win)).toBe(true)
  })
})

describe('startPush', () => {
  it('does nothing outside the app', async () => {
    const stop = await startPush(vi.fn(), {} as Window)
    expect(stop).toBeTypeOf('function')
  })

  it('asks permission, registers the device and sends the token to the server', async () => {
    const t = setup('prompt')
    const fetchMock = vi.fn().mockResolvedValue({ ok: true })
    vi.stubGlobal('fetch', fetchMock)

    await startPush(vi.fn(), t.win)
    expect(t.push.requestPermissions).toHaveBeenCalled()
    expect(t.push.register).toHaveBeenCalled()

    t.listeners.registration({ value: 'fcm-token-1' } as never)
    await vi.waitFor(() => expect(fetchMock).toHaveBeenCalled())

    const [url, init] = fetchMock.mock.calls[0]
    expect(url).toBe('/api/me/push-token')
    expect(init.method).toBe('POST')
    expect(init.credentials).toBe('include')
    expect(JSON.parse(init.body)).toEqual({ token: 'fcm-token-1' })
    await vi.waitFor(() => expect(localStorage.getItem('dissonance:pushToken')).toBe('fcm-token-1'))
  })

  it('creates the high-importance channel, with the Dissonance sound, the server sends pushes to', async () => {
    const t = setup('granted')
    const createChannel = vi.fn().mockResolvedValue(undefined)
    ;(t.push as Record<string, unknown>).createChannel = createChannel

    await startPush(vi.fn(), t.win)

    expect(createChannel).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'messages_v2', importance: 4, sound: 'dissonance_notify' }),
    )
    expect(t.push.register).toHaveBeenCalled()
  })

  it('does not create the channel in an APK that does not ship the sound file yet', async () => {
    for (const build of ['1', null]) {
      const t = setup('granted', 'granted', build)
      const createChannel = vi.fn().mockResolvedValue(undefined)
      ;(t.push as Record<string, unknown>).createChannel = createChannel

      await startPush(vi.fn(), t.win)

      expect(createChannel).not.toHaveBeenCalled()
      expect(t.push.register).toHaveBeenCalled()
    }
  })

  it('still registers when the channel cannot be created', async () => {
    const t = setup('granted')
    ;(t.push as Record<string, unknown>).createChannel = vi.fn().mockRejectedValue(new Error('nope'))
    vi.spyOn(console, 'warn').mockImplementation(() => {})

    await startPush(vi.fn(), t.win)

    expect(t.push.register).toHaveBeenCalled()
  })

  it('does not ask again when already granted', async () => {
    const t = setup('granted')
    vi.stubGlobal('fetch', vi.fn())
    await startPush(vi.fn(), t.win)
    expect(t.push.requestPermissions).not.toHaveBeenCalled()
    expect(t.push.register).toHaveBeenCalled()
  })

  it('stops quietly when the user denies', async () => {
    const t = setup('prompt', 'denied')
    await startPush(vi.fn(), t.win)
    expect(t.push.register).not.toHaveBeenCalled()
  })

  it('opens the conversation of a tapped notification, but not a foreign link', async () => {
    const t = setup('granted')
    const onOpen = vi.fn()
    await startPush(onOpen, t.win)

    t.listeners.pushNotificationActionPerformed({ notification: { data: { url: '/app/dm/c1' } } } as never)
    expect(onOpen).toHaveBeenCalledWith('/app/dm/c1')

    t.listeners.pushNotificationActionPerformed({ notification: { data: { url: 'https://evil.example' } } } as never)
    expect(onOpen).toHaveBeenCalledTimes(1)
  })

  it('removes the listeners on cleanup', async () => {
    const t = setup('granted')
    const stop = await startPush(vi.fn(), t.win)
    stop()
    expect(t.remove).toHaveBeenCalledTimes(2)
  })
})

describe('watchAppActive', () => {
  function appWin(platform = 'android') {
    let appCb: (s: { isActive: boolean }) => void = () => {}
    const remove = vi.fn().mockResolvedValue(undefined)
    const addListener = vi.fn(async (_e: string, cb: (s: { isActive: boolean }) => void) => {
      appCb = cb
      return { remove }
    })
    const win = {
      Capacitor: { isNativePlatform: () => true, getPlatform: () => platform, Plugins: { App: { addListener } } },
      document,
    } as unknown as Window
    return { win, addListener, remove, emit: (isActive: boolean) => appCb({ isActive }) }
  }

  it('does nothing outside the Android app', () => {
    const t = appWin('ios')
    const stop = watchAppActive(vi.fn(), t.win)
    expect(t.addListener).not.toHaveBeenCalled()
    expect(stop).toBeTypeOf('function')
  })

  it('reports when the app goes to the background and comes back', () => {
    const t = appWin()
    const onChange = vi.fn()
    watchAppActive(onChange, t.win)

    t.emit(false)
    t.emit(true)

    expect(onChange.mock.calls).toEqual([[false], [true]])
  })

  it('reports page visibility changes', () => {
    const t = appWin()
    const onChange = vi.fn()
    watchAppActive(onChange, t.win)

    document.dispatchEvent(new Event('visibilitychange'))

    expect(onChange).toHaveBeenCalledWith(document.visibilityState === 'visible')
  })

  it('stops listening on cleanup', async () => {
    const t = appWin()
    const onChange = vi.fn()
    const stop = watchAppActive(onChange, t.win)
    await Promise.resolve()
    stop()

    await vi.waitFor(() => expect(t.remove).toHaveBeenCalledTimes(1))
    document.dispatchEvent(new Event('visibilitychange'))
    expect(onChange).not.toHaveBeenCalled()
  })
})

describe('stopPush', () => {
  it('removes this device token from the server and forgets it', async () => {
    localStorage.setItem('dissonance:pushToken', 'fcm-token-1')
    const fetchMock = vi.fn().mockResolvedValue({ ok: true })
    vi.stubGlobal('fetch', fetchMock)

    await stopPush()

    expect(fetchMock.mock.calls[0][1].method).toBe('DELETE')
    expect(JSON.parse(fetchMock.mock.calls[0][1].body)).toEqual({ token: 'fcm-token-1' })
    expect(localStorage.getItem('dissonance:pushToken')).toBeNull()
  })

  it('does nothing without a token, and never blocks the logout on a network error', async () => {
    const fetchMock = vi.fn().mockRejectedValue(new Error('offline'))
    vi.stubGlobal('fetch', fetchMock)

    await stopPush()
    expect(fetchMock).not.toHaveBeenCalled()

    localStorage.setItem('dissonance:pushToken', 'fcm-token-1')
    await expect(stopPush()).resolves.toBeUndefined()
    expect(localStorage.getItem('dissonance:pushToken')).toBeNull()
  })
})
