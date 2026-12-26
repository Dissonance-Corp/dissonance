import { useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Download } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useWowAccent } from '@/hooks/useWowAccent'
import { getDesktopBridge } from '@/lib/gameActivity'
import { toast } from '@/stores/toastStore'

const QUERY_KEY = ['wow-addon-status']

/**
 * "Atualizar addon" perto do personagem do próprio usuário: aparece só no app de desktop
 * quando o addon instalado no jogo é mais antigo que o que vem com o app (por exemplo, com a
 * opção do addon desligada, em que a atualização automática não roda). Atualiza na hora.
 */
export function WowAddonUpdateButton() {
  const { t } = useTranslation()
  const accent = useWowAccent()
  const queryClient = useQueryClient()
  const bridge = getDesktopBridge()
  const supported = typeof bridge?.getWowAddonStatus === 'function' && typeof bridge?.updateWowAddon === 'function'
  const [busy, setBusy] = useState(false)

  const status = useQuery({
    queryKey: QUERY_KEY,
    queryFn: async () => (await bridge!.getWowAddonStatus!().catch(() => null)) ?? { outdated: false },
    enabled: supported,
    staleTime: 60_000,
  })

  if (!supported || status.data?.outdated !== true) return null

  async function update() {
    setBusy(true)
    try {
      const updated = await bridge!.updateWowAddon!()
      if (updated) toast.success(t('wow.addon.updated'))
      else toast.error(t('wow.addon.updateFailed'))
      await queryClient.invalidateQueries({ queryKey: QUERY_KEY })
    } catch {
      toast.error(t('wow.addon.updateFailed'))
    } finally {
      setBusy(false)
    }
  }

  return (
    <button
      type="button"
      onClick={update}
      disabled={busy}
      className="flex h-9 w-full items-center justify-center gap-2 rounded-[10px] bg-bg-primary text-[13px] font-extrabold text-text-primary transition-colors hover:bg-line cursor-pointer disabled:cursor-wait disabled:opacity-60"
      style={{ boxShadow: `inset 0 0 0 1px ${accent}55` }}
      data-testid="wow-addon-update-button"
    >
      <Download size={15} style={{ color: accent }} aria-hidden />
      {busy ? t('wow.addon.updating') : t('wow.addon.update', { version: status.data.bundled ?? '' })}
    </button>
  )
}
