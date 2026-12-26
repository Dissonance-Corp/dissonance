import { getActiveVideoTrack, type VoiceParticipant } from '@/stores/voiceStore'

export interface SpotlightOptions {
  /**
   * Phones: with no live going, put a camera in the spotlight on its own (someone else's
   * first, yours when you are alone), like a video call app. Computers keep the grid.
   */
  autoCamera?: boolean
  /** Phones: the user asked for the grid, so only a camera they pick is enlarged. */
  forceGrid?: boolean
}

/**
 * Who the voice panel puts in the big spotlight: the participant the user picked
 * (a camera or a screen share, as long as it is still on), otherwise the first live
 * screen share. On computers a camera is never focused on its own, only when picked, so a
 * call without a share stays a grid (phones opt in with `autoCamera`). `null` = show the grid.
 */
export function pickSpotlight(
  participants: VoiceParticipant[],
  selectedId: string | null,
  { autoCamera = false, forceGrid = false }: SpotlightOptions = {}
): VoiceParticipant | null {
  const picked = selectedId ? participants.find((p) => p.identity === selectedId) : undefined
  if (picked && getActiveVideoTrack(picked)) return picked
  if (forceGrid) return null
  const live = participants.find((p) => p.screenTrack)
  if (live) return live
  if (!autoCamera) return null
  return (
    participants.find((p) => !p.isLocal && getActiveVideoTrack(p)) ?? participants.find((p) => getActiveVideoTrack(p)) ?? null
  )
}
