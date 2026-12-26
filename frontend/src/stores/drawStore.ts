import { create } from 'zustand'
import type { DrawFade, DrawPolicy } from '@/lib/drawStrokes'

/**
 * Drawing over lives, shared between the call (hooks/useVoice, which hears every message) and
 * the drawing layer (components/voice/ScreenShareAnnotation):
 *
 * - `policies`: who may draw on each person's live, as they announced it (keyed by their
 *   identity). Someone who never announced one (an older app) allows everyone.
 * - `fades`: how long pen strokes stay on each person's live (seconds), announced with the
 *   policy; none (an older app) = until erased.
 * - `cleared`: bumped when the person sharing clears their own live from this app: the
 *   layer over that live empties itself (my own messages don't come back to me).
 */
interface DrawState {
  policies: Record<string, DrawPolicy>
  fades: Record<string, DrawFade>
  cleared: Record<string, number>
  setPolicy: (identity: string, policy: DrawPolicy, fade?: DrawFade) => void
  forget: (identity: string) => void
  clear: (identity: string) => void
}

export const useDrawStore = create<DrawState>((set) => ({
  policies: {},
  fades: {},
  cleared: {},
  setPolicy: (identity, policy, fade = 0) =>
    set((s) => ({ policies: { ...s.policies, [identity]: policy }, fades: { ...s.fades, [identity]: fade } })),
  forget: (identity) =>
    set((s) => {
      const { [identity]: _gone, ...policies } = s.policies
      const { [identity]: _fade, ...fades } = s.fades
      return { policies, fades }
    }),
  clear: (identity) => set((s) => ({ cleared: { ...s.cleared, [identity]: (s.cleared[identity] ?? 0) + 1 } })),
}))

/** Who may draw on `identity`'s live. */
export function policyOf(identity: string): DrawPolicy {
  return useDrawStore.getState().policies[identity] ?? 'all'
}
