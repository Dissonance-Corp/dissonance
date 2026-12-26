import { create } from 'zustand'
import { castSender } from '@/lib/cast'

/** A call's screen being cast to a TV right now. */
export interface ActiveCast {
  channelId: string
  /** LiveKit identity of whose screen the TV is playing. */
  sharerId: string
  deviceName: string | null
}

interface ScreenCastState {
  casting: ActiveCast | null
}

export const useScreenCastStore = create<ScreenCastState>(() => ({ casting: null }))

let stopWatchingTv: (() => void) | null = null

/** Whichever way the cast ends (this page, the TV, the browser's Cast menu), the screen comes back. */
export function endCasting(): void {
  stopWatchingTv?.()
  stopWatchingTv = null
  if (useScreenCastStore.getState().casting) useScreenCastStore.setState({ casting: null })
}

/** Ends the TV session on purpose (the user's stop key, leaving the call). Nothing to do when not casting. */
export function stopCasting(): void {
  if (!useScreenCastStore.getState().casting) return
  castSender().endSession(true)
  endCasting()
}

/**
 * The TV is playing `cast`: this browser stops receiving that live (it would only duplicate it).
 * Lives here, not in a component, so it holds while the user is on another page, and ends by
 * itself when the TV session does.
 */
export function beginCasting(cast: ActiveCast): void {
  stopWatchingTv?.()
  useScreenCastStore.setState({ casting: cast })
  stopWatchingTv = castSender().subscribe((state) => {
    if (state.status !== 'connected') endCasting()
  })
}

/** Is the TV playing this person's live in this call? Then this browser does not need it. */
export function isCastingLive(channelId: string | null, sharerId: string): boolean {
  const cast = useScreenCastStore.getState().casting
  return cast !== null && cast.channelId === channelId && cast.sharerId === sharerId
}
