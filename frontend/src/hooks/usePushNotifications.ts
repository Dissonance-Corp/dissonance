import { useEffect } from 'react'
import { useNavigate } from 'react-router-dom'
import { useAuth } from '@/hooks/useAuth'
import { startPush, watchAppActive } from '@/lib/pushNotifications'
import { setPresenceActive } from '@/stores/presenceStore'

/**
 * No app Android: registra o aparelho para receber push, abre a conversa quando o
 * usuário toca numa notificação e avisa o servidor quando o app vai para segundo
 * plano (para o push chegar mesmo com o socket ainda aberto). No navegador e no
 * desktop não faz nada.
 */
export function usePushNotifications() {
  const { currentUser } = useAuth()
  const navigate = useNavigate()
  const userId = currentUser?.id

  useEffect(() => {
    if (!userId) return

    let stop: (() => void) | undefined
    let cancelled = false

    startPush((path) => navigate(path))
      .then((cleanup) => {
        if (cancelled) cleanup()
        else stop = cleanup
      })
      .catch((err) => console.warn('Push setup failed:', err))

    const stopWatching = watchAppActive(setPresenceActive)

    return () => {
      cancelled = true
      stop?.()
      stopWatching()
    }
  }, [userId, navigate])
}
