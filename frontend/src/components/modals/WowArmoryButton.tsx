import { lazy, Suspense, useState } from 'react'
import { ScrollText } from 'lucide-react'
import { useTranslation } from 'react-i18next'
// The Armory (its art included) loads when opened.
const WowArmoryModal = lazy(() => import('@/components/modals/WowArmoryModal').then((m) => ({ default: m.WowArmoryModal })))
import { useWowAccent } from '@/hooks/useWowAccent'

/**
 * "Mais detalhes" sob o card do personagem: abre o Armory (equipamentos, tooltips) do jogador.
 * `characterKey` escolhe o personagem da lista do perfil; sem ele abre o mais recente.
 */
export function WowArmoryButton({ userId, characterKey }: { userId: string; characterKey?: string }) {
  const { t } = useTranslation()
  const accent = useWowAccent()
  const [open, setOpen] = useState(false)

  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        className="flex h-9 w-full items-center justify-center gap-2 rounded-[10px] bg-bg-primary text-[13px] font-extrabold text-text-primary transition-colors hover:bg-line cursor-pointer"
        style={{ boxShadow: `inset 0 0 0 1px ${accent}55` }}
        data-testid="wow-armory-button"
      >
        <ScrollText size={15} style={{ color: accent }} aria-hidden />
        {t('wow.armory.moreDetails')}
      </button>
      {open && (
        <Suspense fallback={null}>
          <WowArmoryModal userId={userId} characterKey={characterKey} open={open} onOpenChange={setOpen} />
        </Suspense>
      )}
    </>
  )
}
