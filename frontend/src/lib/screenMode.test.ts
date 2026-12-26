import { describe, it, expect, vi } from 'vitest'
import { enterScreenMode, exitScreenMode, onScreenModeExit } from './screenMode'

function appWindow(plugin?: object) {
  const doc = Object.assign(new EventTarget(), { fullscreenElement: null as Element | null, exitFullscreen: vi.fn() })
  return {
    Capacitor: { isNativePlatform: () => true, getPlatform: () => 'android', Plugins: plugin ? { ScreenMode: plugin } : {} },
    document: doc,
    screen: { orientation: { lock: vi.fn(async () => {}), unlock: vi.fn() } },
  } as unknown as Window & { document: typeof doc; screen: { orientation: { lock: ReturnType<typeof vi.fn>; unlock: ReturnType<typeof vi.fn> } } }
}

function browserWindow() {
  const doc = Object.assign(new EventTarget(), { fullscreenElement: null as Element | null, exitFullscreen: vi.fn(async () => {}) })
  return {
    document: doc,
    screen: { orientation: { lock: vi.fn(async () => {}), unlock: vi.fn() } },
  } as unknown as Window & { document: typeof doc; screen: { orientation: { lock: ReturnType<typeof vi.fn>; unlock: ReturnType<typeof vi.fn> } } }
}

const element = () => ({ requestFullscreen: vi.fn(async () => {}) }) as unknown as HTMLElement & { requestFullscreen: ReturnType<typeof vi.fn> }

describe('in the Android app', () => {
  it('asks the native plugin for landscape when the picture is wide', async () => {
    const plugin = { enter: vi.fn(async () => {}), exit: vi.fn(async () => {}), addListener: vi.fn() }
    await enterScreenMode(element(), { landscape: true }, appWindow(plugin))
    expect(plugin.enter).toHaveBeenCalledWith({ orientation: 'landscape' })
  })

  it('leaves the phone free to rotate when the picture is not wide', async () => {
    const plugin = { enter: vi.fn(async () => {}), exit: vi.fn(async () => {}), addListener: vi.fn() }
    await enterScreenMode(element(), { landscape: false }, appWindow(plugin))
    expect(plugin.enter).toHaveBeenCalledWith({ orientation: 'auto' })
  })

  it('never tries the Fullscreen API (the WebView would leave it at once)', async () => {
    const el = element()
    const win = appWindow()
    await enterScreenMode(el, { landscape: true }, win)
    expect(el.requestFullscreen).not.toHaveBeenCalled()
    expect(win.screen.orientation.lock).not.toHaveBeenCalled()
  })

  it('exits through the plugin', async () => {
    const plugin = { enter: vi.fn(), exit: vi.fn(async () => {}), addListener: vi.fn() }
    await exitScreenMode(appWindow(plugin))
    expect(plugin.exit).toHaveBeenCalled()
  })

  it('tells the page when the back button leaves fullscreen, until it stops listening', async () => {
    const remove = vi.fn()
    let fire: () => void = () => {}
    const plugin = {
      enter: vi.fn(),
      exit: vi.fn(),
      addListener: vi.fn(async (_e: string, cb: () => void) => {
        fire = cb
        return { remove }
      }),
    }
    const onExit = vi.fn()
    const stop = onScreenModeExit(onExit, appWindow(plugin))
    await Promise.resolve()

    fire()
    expect(onExit).toHaveBeenCalledTimes(1)

    stop()
    expect(remove).toHaveBeenCalled()
  })

  it('removes the listener even if it stops before the plugin answered', async () => {
    const remove = vi.fn()
    const plugin = { enter: vi.fn(), exit: vi.fn(), addListener: vi.fn(async () => ({ remove })) }
    const stop = onScreenModeExit(vi.fn(), appWindow(plugin))
    stop()
    await Promise.resolve()
    await Promise.resolve()
    expect(remove).toHaveBeenCalled()
  })
})

describe('in a mobile browser', () => {
  it('goes fullscreen and locks landscape for a wide picture', async () => {
    const el = element()
    const win = browserWindow()
    await enterScreenMode(el, { landscape: true }, win)
    expect(el.requestFullscreen).toHaveBeenCalled()
    expect(win.screen.orientation.lock).toHaveBeenCalledWith('landscape')
  })

  it('goes fullscreen without locking the orientation otherwise', async () => {
    const el = element()
    const win = browserWindow()
    await enterScreenMode(el, { landscape: false }, win)
    expect(el.requestFullscreen).toHaveBeenCalled()
    expect(win.screen.orientation.lock).not.toHaveBeenCalled()
  })

  it('does not throw when the browser refuses the orientation lock', async () => {
    const win = browserWindow()
    win.screen.orientation.lock.mockRejectedValueOnce(new Error('NotSupportedError'))
    await expect(enterScreenMode(element(), { landscape: true }, win)).resolves.toBeUndefined()
  })

  it('leaving restores the orientation', async () => {
    const win = browserWindow()
    win.document.fullscreenElement = {} as Element
    await exitScreenMode(win)
    expect(win.document.exitFullscreen).toHaveBeenCalled()
    expect(win.screen.orientation.unlock).toHaveBeenCalled()
  })

  it('tells the page when the browser leaves fullscreen, not when it enters', () => {
    const win = browserWindow()
    const onExit = vi.fn()
    const stop = onScreenModeExit(onExit, win)

    win.document.fullscreenElement = {} as Element
    win.document.dispatchEvent(new Event('fullscreenchange'))
    expect(onExit).not.toHaveBeenCalled()

    win.document.fullscreenElement = null
    win.document.dispatchEvent(new Event('fullscreenchange'))
    expect(onExit).toHaveBeenCalledTimes(1)

    stop()
    win.document.dispatchEvent(new Event('fullscreenchange'))
    expect(onExit).toHaveBeenCalledTimes(1)
  })
})
