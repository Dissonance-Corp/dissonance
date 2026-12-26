/**
 * Phoenix Socket client singleton.
 *
 * Usage:
 *   import { getSocket } from '@/lib/socket'
 *   const socket = getSocket(currentUser.id)
 *   socket.connect()
 *
 * The socket signs in with the session cookie, like every API call: the token never
 * reaches JavaScript (the cookie is HttpOnly), so a script injected into the page can't
 * read it and use the account elsewhere. The user id only says when to rebuild the
 * socket (someone else signed in).
 */

import { Socket } from 'phoenix'
import { useSocketStore } from '@/stores/socketStore'
import { reviveSocketIfDead } from '@/lib/socketHealth'
import { guestSession, isGuestTab } from '@/lib/guestSession'

let _socket: Socket | null = null
let _currentUser: string | undefined = undefined
let _backgroundReconnect = false
let _healthWatched = false

/**
 * A socket can look open and be dead (network switched, phone woke from sleep). Whenever
 * the page returns, the app resumes or the network comes back, the socket answers a real
 * ping or it is rebuilt at once, instead of waiting for the next heartbeat to time out.
 */
function watchSocketHealth() {
  if (_healthWatched || typeof window === 'undefined') return
  _healthWatched = true
  let checking = false
  const check = () => {
    const socket = _socket
    if (!socket || checking) return
    checking = true
    void reviveSocketIfDead(socket).finally(() => {
      checking = false
    })
  }
  window.addEventListener('online', check)
  document.addEventListener('resume', check)
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') check()
  })
}

/**
 * Phoenix does not reconnect while the page is hidden (a browser tab nobody is looking at, a
 * minimized window). A voice call goes on in the background, and the socket is what tells
 * the others you are still in the room: while `enabled`, the page counts as visible to the
 * socket, so a dropped connection is retried instead of left closed until the app returns.
 */
export function setSocketBackgroundReconnect(enabled: boolean) {
  _backgroundReconnect = enabled
}

function keepAliveInBackground(socket: Socket) {
  Object.defineProperty(socket, 'pageHidden', {
    configurable: true,
    get: () => !_backgroundReconnect && typeof document !== 'undefined' && document.visibilityState === 'hidden',
  })
}

export function getSocket(userId?: string | null): Socket {
  const user = userId ?? undefined
  if (!_socket || (user && user !== _currentUser)) {
    if (_socket) {
      _socket.disconnect()
    }
    _currentUser = user
    // A guest tab (lib/guestSession) has no cookie here: its own socket, with its token.
    _socket = isGuestTab()
      ? new Socket('/socket/guest', { params: () => ({ token: guestSession()?.token ?? '' }) })
      : new Socket('/socket')
    keepAliveInBackground(_socket)
    watchSocketHealth()

    _socket.onOpen(() => {
      useSocketStore.getState().setStatus('connected')
    })

    _socket.onClose(() => {
      useSocketStore.getState().setStatus('disconnected')
    })

    _socket.onError(() => {
      useSocketStore.getState().setStatus('disconnected')
    })
  }
  return _socket
}

export function disconnectSocket() {
  if (_socket) {
    _socket.disconnect()
    _socket = null
    _currentUser = undefined
    useSocketStore.getState().setStatus('disconnected')
  }
}
