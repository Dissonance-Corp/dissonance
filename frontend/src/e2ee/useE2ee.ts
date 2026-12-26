/**
 * End-to-end encryption in the app's components (docs/e2ee.md): starting it with the
 * session, and what the conversation list shows for an encrypted last message.
 */
import { useEffect, useLayoutEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { previewText } from './dm'
import { decrypted, onE2eeUpdates, startE2ee, useE2eeStore } from './session'

/**
 * Runs encryption for the signed-in account. In the layout every signed-in page shares,
 * and before any of them loads a conversation (a layout effect runs before the effects of
 * the pages inside it).
 */
export function useE2eeSession(userId: string | undefined) {
  useLayoutEffect(() => {
    if (userId) startE2ee(userId)
  }, [userId])
}

/**
 * What to show for a conversation's last message when it is encrypted: its text if this
 * browser decrypted it, a neutral line otherwise. Null for a message that is not encrypted.
 */
export function useEncryptedPreview(last: { id: string; encrypted?: boolean } | null | undefined): string | null {
  const { t } = useTranslation()
  const status = useE2eeStore((s) => s.status)
  const [found, setFound] = useState<{ id: string; text: string } | null>(null)
  const id = last?.encrypted ? last.id : null

  useEffect(() => {
    if (!id) return
    let live = true
    const read = () => decrypted(id).then((stored) => live && setFound({ id, text: previewText(t, stored) }))
    void read()
    // It may be read later: when the conversation is opened, or when its item arrives.
    const stop = onE2eeUpdates((_conversation, updates) => {
      if (updates.some((u) => u.kind === 'message' && u.message.messageId === id)) void read()
    })
    return () => {
      live = false
      stop()
    }
  }, [id, status, t])

  if (!id) return null
  return found?.id === id ? found.text : t('e2ee.preview')
}
