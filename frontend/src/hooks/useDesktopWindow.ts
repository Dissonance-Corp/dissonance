import { useEffect, useState } from 'react'
import { getDesktopBridge, type DesktopWindowState } from '@/lib/gameActivity'

/**
 * State of the desktop window when the app draws its own title bar (Windows app), or null in
 * a browser, with an older desktop build, or where the native bar is kept (macOS, Linux).
 */
export function useDesktopWindow(): DesktopWindowState | null {
  const [state, setState] = useState<DesktopWindowState | null>(null)

  useEffect(() => {
    const bridge = getDesktopBridge()
    if (!bridge?.getWindowState || !bridge.onWindowState) return
    let alive = true
    const stop = bridge.onWindowState((next) => alive && setState(next.customTitleBar ? next : null))
    bridge
      .getWindowState()
      .then((first) => alive && setState(first?.customTitleBar ? first : null))
      .catch(() => {})
    return () => {
      alive = false
      stop()
    }
  }, [])

  return state
}
