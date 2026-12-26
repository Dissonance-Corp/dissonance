import { toast } from '@/stores/toastStore'
import i18n from '@/i18n'

/**
 * Scrolls smoothly to a message in the chat viewport and briefly highlights it with an animation.
 * Retries for a short period if the message DOM element hasn't finished rendering yet.
 */
export function jumpToMessage(messageId: string, attempt = 0): boolean {
  const el = document.getElementById(`message-${messageId}`)
  if (el) {
    el.scrollIntoView({ behavior: 'smooth', block: 'center' })
    el.classList.add('bg-brand/20', 'transition-colors', 'duration-500')
    setTimeout(() => {
      el.classList.remove('bg-brand/20')
    }, 2000)
    return true
  }
  if (attempt < 12) {
    setTimeout(() => jumpToMessage(messageId, attempt + 1), 250)
    return true
  }
  toast.info(i18n.t('chat.oldMessage'), i18n.t('chat.oldMessageHint'))
  return false
}
