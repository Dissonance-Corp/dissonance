import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { WowForeverIcon, WOW_GOLD } from '@/components/wow/WowIcons'

const SIZE = 112

/**
 * A tela de carregamento do Armory: o ícone do WoW Forever apagado que vai se enchendo de cor e de
 * brilho, de baixo para cima, conforme o progresso. O servidor não informa o andamento real, então o
 * progresso sobe rápido no começo e desacelera perto de 92% até a resposta chegar (a tela some então).
 */
export function WowArmoryLoading({ className }: { className?: string }) {
  const { t } = useTranslation()
  const [progress, setProgress] = useState(4)

  useEffect(() => {
    const timer = window.setInterval(() => setProgress((p) => p + (92 - p) * 0.045), 100)
    return () => window.clearInterval(timer)
  }, [])

  const pct = Math.round(progress)

  return (
    <div className={`flex flex-col items-center justify-center gap-5 ${className ?? ''}`} role="status" data-testid="armory-loading">
      <div
        className="relative"
        style={{ width: SIZE, height: SIZE, filter: `drop-shadow(0 0 ${6 + progress * 0.22}px ${WOW_GOLD}${Math.round(40 + progress * 1.4).toString(16)})` }}
        aria-hidden
      >
        <WowForeverIcon size={SIZE} className="absolute inset-0 opacity-30 grayscale" style={{ filter: 'grayscale(1) brightness(0.55)' }} />
        <WowForeverIcon
          size={SIZE}
          className="absolute inset-0"
          style={{
            clipPath: `inset(${100 - progress}% 0 0 0)`,
            filter: `brightness(${0.85 + progress / 160}) saturate(${0.8 + progress / 250})`,
          }}
        />
      </div>
      <div className="w-44" role="progressbar" aria-label={t('wow.armory.loading')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
        <div className="h-1.5 overflow-hidden rounded-full bg-white/10">
          <div className="h-full rounded-full transition-[width] duration-100" style={{ width: `${pct}%`, background: WOW_GOLD }} />
        </div>
      </div>
      <p className="text-sm font-bold text-text-secondary">
        {t('wow.armory.loading')} <span className="tabular-nums" style={{ color: WOW_GOLD }}>{pct}%</span>
      </p>
    </div>
  )
}
