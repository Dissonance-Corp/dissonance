import { create } from 'zustand'
import type { DmCall } from '@/lib/dmCall'

/**
 * The calls between two friends I am part of, as the server tells them (`dm_call` on
 * `user:<id>`, and `GET /api/dm-calls` whenever that topic is joined again).
 */
interface DmCallState {
  /** By conversation id; a call that ended is gone. */
  calls: Record<string, DmCall>
  /** A video call I started or answered: the camera turns on once the room is up. */
  cameraOnJoin: string | null
  /** The last call that ended, as the server said it (why: `reason`). */
  lastEnded: DmCall | null
  put: (call: DmCall) => void
  setAll: (calls: DmCall[]) => void
  setCameraOnJoin: (conversationId: string | null) => void
}

export const useDmCallStore = create<DmCallState>((set) => ({
  calls: {},
  cameraOnJoin: null,
  lastEnded: null,
  put: (call) =>
    set((s) => {
      const calls = { ...s.calls }
      if (call.state !== 'ended') {
        calls[call.conversationId] = call
        return { calls }
      }
      delete calls[call.conversationId]
      return { calls, lastEnded: call }
    }),
  setAll: (list) => set({ calls: Object.fromEntries(list.filter((c) => c.state !== 'ended').map((c) => [c.conversationId, c])) }),
  setCameraOnJoin: (conversationId) => set({ cameraOnJoin: conversationId }),
}))
