import { useTranslation } from 'react-i18next'
import { useEffect, useState } from 'react'
import { Gamepad2, ScreenShare, X } from 'lucide-react'
import { armGameShare } from '@/hooks/useGameShareSuggestion'
import type { GameShareInfo } from '@/lib/gameActivity'
import { accentFromIcon } from '@/lib/iconAccent'

// Used until the icon is read, and for games whose icon has no vivid colour.
const FALLBACK_ACCENT = '#7667F5'

/**
 * "Jogando <game>" in one row, with a button to share that game's window at once.
 * Shown in the voice panel while the desktop app sees a known game running. The card is
 * tinted with the colour of the game's own icon.
 */
export function GameShareCard({
  game,
  onShare,
  onDismiss,
}: {
  game: GameShareInfo
  onShare: () => void
  onDismiss: () => void
}) {
  const { t } = useTranslation()
  const [accent, setAccent] = useState(FALLBACK_ACCENT)

  useEffect(() => {
    let cancelled = false
    setAccent(FALLBACK_ACCENT)
    if (game.icon) {
      void accentFromIcon(game.icon).then((color) => {
        if (!cancelled && color) setAccent(color)
      })
    }
    return () => {
      cancelled = true
    }
  }, [game.icon])

  async function share() {
    // If the game closed in the meantime nothing is armed and the usual picker opens.
    await armGameShare()
    onShare()
  }

  // One row: icon, "Jogando" + name, then "Transmitir" and the dismiss button beside it.
  return (
    <div
      className="mx-2.5 mb-2 flex items-center gap-2.5 rounded-[13px] py-2 pl-[9px] pr-1.5"
      style={{
        background: `linear-gradient(90deg, ${accent}22, #1E1F23 75%)`,
        boxShadow: `inset 0 0 0 1px ${accent}55`,
      }}
      data-testid="game-share-card"
    >
      {game.icon ? (
        <img
          src={game.icon}
          alt=""
          className="size-[34px] shrink-0 rounded-[9px]"
          style={{ boxShadow: `0 0 0 1.5px ${accent}99` }}
          draggable={false}
        />
      ) : (
        <span
          className="flex size-[34px] shrink-0 items-center justify-center rounded-[9px] bg-bg-surface"
          style={{ color: accent, boxShadow: `0 0 0 1.5px ${accent}99` }}
        >
          <Gamepad2 size={18} />
        </span>
      )}
      <div className="min-w-0 flex-1">
        <p className="text-[9.5px] font-black uppercase leading-none tracking-[0.1em]" style={{ color: accent }}>
          {t('call.playingLabel')}
        </p>
        <p className="mt-[3px] truncate text-[13px] font-extrabold leading-tight text-text-primary" title={game.game}>
          {game.game}
        </p>
      </div>

      <button
        type="button"
        onClick={() => void share()}
        title={t('call.streamGame', { game: game.game })}
        aria-label={t('call.streamGameAria')}
        className="flex h-[30px] shrink-0 items-center gap-1.5 rounded-[10px] bg-brand px-2.5 text-xs font-extrabold text-white transition-colors cursor-pointer hover:bg-brand-hover"
      >
        <ScreenShare size={15} />
        {t('call.stream')}
      </button>
      <button
        type="button"
        onClick={onDismiss}
        title={t('call.dismissSuggestion')}
        aria-label={t('call.dismissSuggestion')}
        className="flex size-5 shrink-0 items-center justify-center rounded-md text-text-muted transition-colors cursor-pointer hover:text-text-primary"
      >
        <X size={13} />
      </button>
    </div>
  )
}
