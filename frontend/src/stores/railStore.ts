/**
 * Which rail folders are open. Kept on this device only: the layout itself is
 * on the server (`useRail`).
 */
import { create } from 'zustand'

const OPEN_KEY = 'dissonance-rail-open-folders'

function readOpen(): Record<string, true> {
  try {
    const list = JSON.parse(localStorage.getItem(OPEN_KEY) ?? '[]')
    return Array.isArray(list) ? Object.fromEntries(list.filter((x) => typeof x === 'string').map((id) => [id, true])) : {}
  } catch {
    return {}
  }
}

function writeOpen(open: Record<string, true>) {
  try {
    localStorage.setItem(OPEN_KEY, JSON.stringify(Object.keys(open)))
  } catch {
    // Private window or blocked storage: it just isn't remembered.
  }
}

interface RailState {
  open: Record<string, true>
  toggle: (folderId: string) => void
}

export const useRailStore = create<RailState>((set) => ({
  open: readOpen(),
  toggle: (folderId) =>
    set((s) => {
      const open = { ...s.open }
      if (open[folderId]) delete open[folderId]
      else open[folderId] = true
      writeOpen(open)
      return { open }
    }),
}))
