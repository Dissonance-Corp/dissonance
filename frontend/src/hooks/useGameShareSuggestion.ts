import { useCallback, useEffect, useState } from 'react'
import { getDesktopBridge, type GameShareInfo } from '@/lib/gameActivity'

// Looking for the game starts a short PowerShell on the desktop app, so it is not done every second.
const POLL_MS = 15_000

/** Accepts only a data: image, so a bad value can never point the <img> at another address. */
export function safeIcon(icon: unknown): string {
  return typeof icon === 'string' && /^data:image\/(png|jpeg|x-icon);base64,[A-Za-z0-9+/=]+$/.test(icon) ? icon : ''
}

/**
 * The game being played, to suggest sharing its window. Only looks while `enabled`
 * (in a call, not sharing yet) and the page is visible. Desktop app on Windows only:
 * anywhere else it stays null. Nothing is sent to the server.
 */
export function useGameShareSuggestion(enabled: boolean) {
  const [info, setInfo] = useState<GameShareInfo | null>(null)
  // The game the user waved away; it comes back when another game starts.
  const [dismissed, setDismissed] = useState<string | null>(null)

  useEffect(() => {
    const bridge = getDesktopBridge()
    if (!bridge?.getGameShareInfo || !enabled) {
      setInfo(null)
      return
    }
    const ask = bridge.getGameShareInfo
    let cancelled = false

    async function tick() {
      if (cancelled || document.visibilityState === 'hidden') return
      try {
        const found = await ask()
        if (cancelled) return
        setInfo(found && typeof found.game === 'string' ? { game: found.game, icon: safeIcon(found.icon) } : null)
      } catch {
        // best effort: the next tick tries again
      }
    }

    void tick()
    const timer = window.setInterval(tick, POLL_MS)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [enabled])

  useEffect(() => {
    if (!info) setDismissed(null)
  }, [info])

  const dismiss = useCallback(() => setDismissed(info?.game ?? null), [info])
  const suggestion = info && info.game !== dismissed ? info : null
  return { suggestion, dismiss }
}

/** Arms the game window for the next share. False when the desktop app no longer has it. */
export async function armGameShare(): Promise<boolean> {
  const bridge = getDesktopBridge()
  if (!bridge?.armGameShare) return false
  try {
    return (await bridge.armGameShare()) === true
  } catch {
    return false
  }
}
