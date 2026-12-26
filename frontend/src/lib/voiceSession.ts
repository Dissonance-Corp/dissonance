/**
 * Remembers the voice call of this tab so a page refresh (Ctrl+R) puts the user back in it.
 *
 * Kept in `sessionStorage`: it survives a reload of the tab but not closing it, and two tabs
 * never share (or steal) each other's call. The entry is written while the user is in a call
 * and removed only when the call really ends (the user leaves, was removed, or it failed) —
 * never because the page is going away, which is exactly what a refresh looks like to LiveKit.
 */

const KEY = 'dissonance:voiceSession'

/**
 * A call is resumed only if the page went away this recently: a refresh takes seconds, while
 * an entry left by a crash or a forgotten tab is not something to jump back into.
 */
export const VOICE_SESSION_MAX_AGE_MS = 2 * 60_000

export interface VoiceSession {
  channelId: string
  serverId: string
  channelName: string
  isMuted: boolean
  isDeafened: boolean
  /** When the page last went away, or the entry was last written (ms since epoch). */
  at: number
}

// Set as soon as the page starts to go away. From then on the call is "interrupted", not ended:
// LiveKit hangs up on `pagehide` and that disconnect must not erase the entry.
let pageLeaving = false

function storage(): Storage | null {
  try {
    return typeof sessionStorage === 'undefined' ? null : sessionStorage
  } catch {
    return null
  }
}

/** The page is going away: stamp the entry with the time, which is what "fresh" is measured from. */
function touch(now: number = Date.now()) {
  try {
    const raw = storage()?.getItem(KEY)
    if (raw) storage()?.setItem(KEY, JSON.stringify({ ...JSON.parse(raw), at: now }))
  } catch {
    // ignore
  }
}

if (typeof window !== 'undefined') {
  window.addEventListener('beforeunload', () => {
    touch()
    pageLeaving = true
    // The browser's "leave this page?" prompt can be cancelled: then the page stays.
    window.setTimeout(() => {
      pageLeaving = false
    }, 3000)
  })
  window.addEventListener('pagehide', () => {
    touch()
    pageLeaving = true
  })
  // Restored from the back/forward cache: the page is alive again.
  window.addEventListener('pageshow', () => {
    pageLeaving = false
  })
}

export function saveVoiceSession(session: Omit<VoiceSession, 'at'>, now: number = Date.now()) {
  if (pageLeaving) return
  try {
    storage()?.setItem(KEY, JSON.stringify({ ...session, at: now }))
  } catch {
    // Storage full or blocked: the call just will not survive a refresh.
  }
}

/** The call to resume, or null when there is none, it is too old, or it is unreadable. */
export function loadVoiceSession(now: number = Date.now()): VoiceSession | null {
  const raw = storage()?.getItem(KEY)
  if (!raw) return null
  try {
    const s = JSON.parse(raw) as Partial<VoiceSession>
    if (
      typeof s.channelId !== 'string' ||
      typeof s.serverId !== 'string' ||
      typeof s.channelName !== 'string' ||
      typeof s.at !== 'number' ||
      now - s.at > VOICE_SESSION_MAX_AGE_MS
    ) {
      return null
    }
    return {
      channelId: s.channelId,
      serverId: s.serverId,
      channelName: s.channelName,
      isMuted: s.isMuted === true,
      isDeafened: s.isDeafened === true,
      at: s.at,
    }
  } catch {
    return null
  }
}

/** The call ended for real. Does nothing while the page is going away (see above). */
export function clearVoiceSession() {
  if (pageLeaving) return
  try {
    storage()?.removeItem(KEY)
  } catch {
    // ignore
  }
}

/** Test helper: back to a freshly loaded page. */
export function resetVoiceSessionForTests() {
  pageLeaving = false
  try {
    storage()?.removeItem(KEY)
  } catch {
    // ignore
  }
}
