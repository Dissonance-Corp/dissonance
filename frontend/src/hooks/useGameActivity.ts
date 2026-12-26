import { useEffect } from 'react'
import { useAuth } from '@/hooks/useAuth'
import { getDesktopBridge } from '@/lib/gameActivity'
import { isWowGame, parseOtherWowCharacters, parseWowCharacter, type WowCharacter } from '@/lib/wowCharacter'
import { updateGlobalGame, type GameArt } from '@/stores/presenceStore'

// How often the desktop app is asked which game is running (and a heartbeat is sent).
const POLL_MS = 30_000

/**
 * Reports the game being played to the server, but only when ALL of these hold:
 * the user is running the desktop app, turned on "game activity" in settings, and the
 * window is visible. Turning the switch off stops everything immediately.
 *
 * For World of Warcraft it also sends the character the Dissonance addon saved (when the
 * user let the desktop app install it), so the profile can show it.
 */
export function useGameActivity() {
  const { currentUser } = useAuth()
  const enabled = currentUser?.showGameActivity === true

  useEffect(() => {
    const bridge = getDesktopBridge()
    if (!bridge || !enabled) return

    let cancelled = false
    // Games whose icon this session already sent (true) or could not send (false: not again).
    const iconSent = new Map<string, boolean>()

    /**
     * The game's pictures: its Steam app id, and its icon (the executable's), sent to the server
     * once per game. Only from the game that has a window, and only when it is the same game.
     */
    async function readArt(game: string): Promise<GameArt> {
      if (typeof bridge!.getGameShareInfo !== 'function') return {}
      try {
        const info = await bridge!.getGameShareInfo()
        if (!info || info.game !== game) return {}
        const steamAppId =
          typeof info.steamAppId === 'number' && Number.isInteger(info.steamAppId) && info.steamAppId > 0
            ? info.steamAppId
            : null
        if (!iconSent.has(game) && typeof info.icon === 'string' && info.icon.startsWith('data:image/')) {
          const res = await fetch('/api/me/game-icon', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            credentials: 'include',
            body: JSON.stringify({ game, image: info.icon }),
          })
          // A server without Redis (503) may have it later: only a refusal is final.
          if (res.ok) iconSent.set(game, true)
          else if (res.status === 422) iconSent.set(game, false)
        }
        return { steamAppId, hasIcon: iconSent.get(game) === true }
      } catch {
        return {}
      }
    }

    // The character played last, and the player's other saved ones (so the profile lists all).
    async function readCharacters(game: string): Promise<{ character: WowCharacter | null; others: WowCharacter[] }> {
      const none = { character: null, others: [] }
      if (!isWowGame(game) || typeof bridge!.getWowCharacter !== 'function') return none
      try {
        const raw = await bridge!.getWowCharacter()
        const character = parseWowCharacter(raw)
        return character ? { character, others: parseOtherWowCharacters(raw) } : none
      } catch {
        return none
      }
    }

    async function tick() {
      if (cancelled) return
      try {
        const game = await bridge!.getCurrentGame()
        if (cancelled) return
        if (typeof game !== 'string' || game === '') {
          updateGlobalGame(null)
          return
        }
        const [{ character, others }, art] = await Promise.all([readCharacters(game), readArt(game)])
        if (cancelled) return
        updateGlobalGame(game, character, art)
        await fetch('/api/me/activity', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          credentials: 'include',
          body: JSON.stringify(character ? { game, character, characters: others } : { game }),
        })
      } catch {
        // best effort: the next tick tries again
      }
    }

    tick()
    const timer = window.setInterval(tick, POLL_MS)
    return () => {
      cancelled = true
      window.clearInterval(timer)
      updateGlobalGame(null) // switched off or leaving: nobody should keep seeing the game
    }
  }, [enabled])
}
