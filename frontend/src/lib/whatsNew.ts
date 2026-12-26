import { create } from 'zustand'
import list from './whatsNew.json'
import { tourSeen } from './tour'

/**
 * "Novidades": what changed, shown once after an update (`components/WhatsNew`). The releases
 * are in `whatsNew.json`, newest first, their texts in the catalog (`whatsNew.<id>.<key>.title`
 * and `.body`); the desktop app bakes the same file in (`views/whats_new.rs`). A client knows
 * the releases it was built with, so a new one shows up with the update that brings it.
 * How to add one: docs/whats-new.md.
 */

export type Platform = 'web' | 'desktop'

export interface ReleaseItem {
  key: string
  kind: 'new' | 'fix'
  on: Platform[]
}

export interface Release {
  /** Grows by one each time. */
  id: number
  /** The day it came out (YYYY-MM-DD). */
  date: string
  items: ReleaseItem[]
}

export const RELEASES = list as Release[]

/** Someone away for long sees the latest ones, not everything. */
export const MAX_SHOWN = 3

/** The releases after `seen` that have something for `platform`, newest first. */
export function unseen(releases: Release[], seen: number, platform: Platform): Release[] {
  return releases
    .filter((r) => r.id > seen)
    .map((r) => ({ ...r, items: r.items.filter((i) => i.on.includes(platform)) }))
    .filter((r) => r.items.length > 0)
    .sort((a, b) => b.id - a.id)
    .slice(0, MAX_SHOWN)
}

export function latestId(releases: Release[]): number {
  return releases.reduce((max, r) => Math.max(max, r.id), 0)
}

const SEEN_KEY = (userId: string) => `dissonance-news-seen:${userId}`

/** The last release seen by this account in this browser; null when none was recorded. */
function seenId(userId: string): number | null {
  try {
    const saved = localStorage.getItem(SEEN_KEY(userId))
    return saved === null ? null : Number(saved) || 0
  } catch {
    // No storage (private mode): don't show it on every page load.
    return latestId(RELEASES)
  }
}

function markSeen(userId: string) {
  try {
    localStorage.setItem(SEEN_KEY(userId), String(latestId(RELEASES)))
  } catch {
    // No storage: nothing to keep.
  }
}

interface WhatsNewState {
  /** The releases on screen; empty when it is closed. */
  shown: Release[]
  userId: string | null
  /** Once, if something is unseen. False when there is nothing to show. */
  maybeOpen: (userId: string) => boolean
  /** The latest ones again (the profile menu). */
  open: () => void
  /** Closes it: seen by this account here. */
  close: () => void
}

export const useWhatsNewStore = create<WhatsNewState>((set, get) => ({
  shown: [],
  userId: null,
  maybeOpen: (userId) => {
    const seen = seenId(userId)
    // New here: the tour shows the app as it is now, so nothing is news to them.
    if (seen === null && !tourSeen(userId)) {
      markSeen(userId)
      return false
    }
    const shown = unseen(RELEASES, seen ?? 0, 'web')
    if (shown.length === 0) return false
    set({ shown, userId })
    return true
  },
  open: () => set({ shown: unseen(RELEASES, 0, 'web'), userId: null }),
  close: () => {
    const { userId } = get()
    if (userId) markSeen(userId)
    set({ shown: [], userId: null })
  },
}))
