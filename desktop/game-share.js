'use strict'

// Remembers the game window the desktop app itself found, and lets the page ask
// for ONE share of it. The page never names a window: it can only say "share the
// game you saw", so a compromised page cannot pick an arbitrary window this way.
const SEEN_TTL_MS = 30_000 // how long a detection stays valid
const ARM_TTL_MS = 15_000 // from the click to the screen-share request

function createGameShare(now = Date.now) {
  let seen = null
  let armed = null
  return {
    /** The latest detection, or null when no game window was found. */
    remember(match) {
      seen = match ? { hwnd: match.hwnd, at: now() } : null
      if (!match) armed = null
    },
    /** Arms the next screen-share request. False when no recent detection exists. */
    arm() {
      if (!seen || now() - seen.at > SEEN_TTL_MS) return false
      armed = { hwnd: seen.hwnd, at: now() }
      return true
    },
    /** Takes the armed window (once), or null when nothing is armed or it expired. */
    consume() {
      const taken = armed
      armed = null
      return taken && now() - taken.at <= ARM_TTL_MS ? taken : null
    },
  }
}

module.exports = { SEEN_TTL_MS, ARM_TTL_MS, createGameShare, gameShare: createGameShare() }
