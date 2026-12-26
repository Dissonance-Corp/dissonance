/**
 * The thread open in the side panel: one at a time, belonging to a text channel.
 * Leaving that channel closes it.
 */

import { create } from 'zustand'

interface ThreadPanelState {
  open: { threadId: string; parentChannelId: string } | null
  openThread: (threadId: string, parentChannelId: string) => void
  close: () => void
}

export const useThreadStore = create<ThreadPanelState>((set) => ({
  open: null,
  openThread: (threadId, parentChannelId) => set({ open: { threadId, parentChannelId } }),
  close: () => set({ open: null }),
}))
