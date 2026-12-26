/** "Copy ID" in the menus (messages, servers): the raw id to the clipboard, with a toast. */
import i18n from '@/i18n'
import { toast } from '@/stores/toastStore'

export async function copyId(id: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(id)
    toast.success(i18n.t('moderation.idCopied'))
  } catch {
    toast.error(i18n.t('moderation.copyIdFailed'))
  }
}
