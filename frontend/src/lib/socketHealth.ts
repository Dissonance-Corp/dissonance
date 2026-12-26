/**
 * Tells a Phoenix socket that only looks open from one that really talks to the server.
 *
 * After the phone changes network, leaves a tunnel or wakes from sleep, the WebSocket can stay
 * "open" for up to a minute (until the next heartbeat times out) with nothing getting through:
 * the others would see us leave the room (presence) although the voice call is still running.
 * Right when the app comes back or the network returns we do a real round trip; no answer in
 * time means the connection is dead, and the socket is rebuilt at once.
 */
import type { Socket } from 'phoenix'

/** How long a probe waits for the server's answer before the connection counts as dead. */
export const PROBE_TIMEOUT_MS = 4000

/**
 * Resolves `true` when the server answered in time. A socket that is not open resolves
 * `false` right away (nothing to probe: the caller reconnects it).
 */
export function probeSocket(socket: Pick<Socket, 'ping'>, timeoutMs = PROBE_TIMEOUT_MS): Promise<boolean> {
  return new Promise((resolve) => {
    let done = false
    const finish = (alive: boolean) => {
      if (done) return
      done = true
      clearTimeout(timer)
      resolve(alive)
    }
    const timer = setTimeout(() => finish(false), timeoutMs)
    const sent = socket.ping(() => finish(true))
    if (!sent) finish(false)
  })
}

/**
 * Probes `socket` and, when it is dead, drops it and connects again. Channels rejoin on their
 * own over the new connection (the presence channel republishes the voice state when it does),
 * so nothing is duplicated: the old connection is closed before the new one is opened.
 * Returns whether a reconnect was needed.
 */
export async function reviveSocketIfDead(
  socket: Pick<Socket, 'ping' | 'disconnect' | 'connect'>,
  timeoutMs = PROBE_TIMEOUT_MS
): Promise<boolean> {
  if (await probeSocket(socket, timeoutMs)) return false
  socket.disconnect()
  socket.connect()
  return true
}
