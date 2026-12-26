/**
 * Calls between two friends from their direct conversation (backend `Dissonance.DmCalls`).
 * A call has a LiveKit room of its own, `dm:<conversation id>`, joined like a voice channel's
 * (useVoice): the voice store's "channel" is that room, with no server. Pure, so it can be tested.
 */

/** A call as the server tells it (`dm_call` on `user:<id>`, `GET /api/dm-calls`). */
export interface DmCall {
  conversationId: string
  state: 'ringing' | 'active' | 'ended'
  callerId: string
  callerName: string | null
  callerAvatar: string | null
  calleeId: string
  /** The caller started it with the camera on. */
  video: boolean
  startedAt: string
  answeredAt: string | null
  /** Who is in the room. */
  participants: string[]
  /** Once it is over: "missed", "declined" or "ended". */
  reason?: string | null
}

const PREFIX = 'dm:'

/** The LiveKit room (and the voice store's channel id) of a conversation's call. */
export function dmRoom(conversationId: string): string {
  return PREFIX + conversationId
}

/** The conversation of a call's room; null for a voice channel. */
export function conversationOfRoom(room: string | null | undefined): string | null {
  return room?.startsWith(PREFIX) ? room.slice(PREFIX.length) : null
}

/** Whether a call is ringing for me (someone else is calling). */
export function ringsForMe(call: DmCall, myId: string | undefined): boolean {
  return call.state === 'ringing' && Boolean(myId) && call.calleeId === myId
}

/** What a call line in the conversation carries (`kind: "call"`). */
export interface CallLineMeta {
  missed?: boolean
  declined?: boolean
  seconds?: number
  video?: boolean
}

type Translate = (key: string, options?: Record<string, unknown>) => string

/** "5 min", "1 h 05 min", "40 s". */
export function callDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds))
  if (s < 60) return `${s} s`
  const minutes = Math.floor(s / 60)
  if (minutes < 60) return `${minutes} min`
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')} min`
}

/** "00:42", "12:05", "1:02:09": how long a call has been going. */
export function callClock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds))
  const two = (n: number) => String(n).padStart(2, '0')
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  return h > 0 ? `${h}:${two(m)}:${two(s % 60)}` : `${two(m)}:${two(s % 60)}`
}

/**
 * The text of a call line: "Ana started a call that lasted 5 min", or a missed one. `mine`:
 * I am the one who called (a missed call reads differently for each side).
 */
export function callLineText(t: Translate, caller: string, meta: CallLineMeta | undefined, mine: boolean): string {
  if (meta?.missed) {
    if (mine) return meta.declined ? t('dmCall.line.declinedByOther') : t('dmCall.line.notAnswered')
    return t('dmCall.line.missed', { name: caller })
  }
  return t('dmCall.line.lasted', { name: caller, duration: callDuration(meta?.seconds ?? 0) })
}
