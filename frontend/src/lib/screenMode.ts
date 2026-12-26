/**
 * Real fullscreen (and landscape) for watching a live or a video call on a phone.
 *
 * - Android app: the Capacitor WebView drops the page's `requestFullscreen`, so the native
 *   `ScreenMode` plugin hides the system bars and turns the phone to landscape. It exists
 *   from build 4 on; an older app only gets the in-page fullscreen (nothing else is tried,
 *   because the WebView would enter and leave fullscreen straight away).
 * - Mobile browser: the Fullscreen API plus the Screen Orientation API, where supported.
 * - Everything else (computers): not used, the in-page fullscreen is enough.
 *
 * Like the other plugins it is reached through `window.Capacitor`: the site is loaded from
 * the server, so nothing from `@capacitor/*` is bundled.
 */
import { isAndroidApp } from '@/lib/voiceResilience'

interface ListenerHandle {
  remove: () => Promise<void> | void
}

interface ScreenModePlugin {
  enter: (options: { orientation: 'landscape' | 'auto' }) => Promise<void>
  exit: () => Promise<void>
  addListener: (event: 'exited', cb: () => void) => Promise<ListenerHandle> | ListenerHandle
}

type Win = Window & { Capacitor?: unknown }

function nativePlugin(win: Win): ScreenModePlugin | null {
  if (!isAndroidApp(win)) return null
  const cap = win.Capacitor as { Plugins?: { ScreenMode?: ScreenModePlugin } }
  return cap.Plugins?.ScreenMode ?? null
}

/**
 * Enters fullscreen. `landscape` turns the phone sideways (for wide pictures such as a
 * shared screen); otherwise the phone is left free to rotate. Never throws: where it is not
 * supported the caller's in-page fullscreen still works.
 */
export async function enterScreenMode(
  target: HTMLElement | null,
  { landscape }: { landscape: boolean },
  win: Win = window
): Promise<void> {
  try {
    const native = nativePlugin(win)
    if (native) {
      await native.enter({ orientation: landscape ? 'landscape' : 'auto' })
      return
    }
    if (isAndroidApp(win)) return
    await target?.requestFullscreen?.()
    // `lock` / `unlock` are missing from TypeScript's DOM typings.
    const orientation = win.screen.orientation as ScreenOrientation & {
      lock?: (orientation: string) => Promise<void>
    }
    if (landscape) await orientation?.lock?.('landscape')
  } catch (e) {
    console.warn('[Dissonance] Could not enter fullscreen:', e)
  }
}

/** Leaves fullscreen and gives the phone back the orientation it had before. */
export async function exitScreenMode(win: Win = window): Promise<void> {
  try {
    const native = nativePlugin(win)
    if (native) {
      await native.exit()
      return
    }
    if (isAndroidApp(win)) return
    if (win.document.fullscreenElement) await win.document.exitFullscreen()
    win.screen.orientation?.unlock?.()
  } catch (e) {
    console.warn('[Dissonance] Could not leave fullscreen:', e)
  }
}

/**
 * Calls `onExit` when the system takes the user out of fullscreen by itself (the Android
 * back button, the browser's own exit gesture). Returns the function that stops listening.
 */
export function onScreenModeExit(onExit: () => void, win: Win = window): () => void {
  const native = nativePlugin(win)
  if (native) {
    let removed = false
    const handles: ListenerHandle[] = []
    void Promise.resolve(native.addListener('exited', onExit)).then((h) => (removed ? void h.remove() : handles.push(h)))
    return () => {
      removed = true
      handles.forEach((h) => void h.remove())
    }
  }

  const onChange = () => {
    if (!win.document.fullscreenElement) onExit()
  }
  win.document.addEventListener('fullscreenchange', onChange)
  return () => win.document.removeEventListener('fullscreenchange', onChange)
}
