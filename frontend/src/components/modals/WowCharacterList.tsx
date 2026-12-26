import { useState } from 'react'
import { ChevronDown } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { WowCharacterLine } from '@/components/modals/WowCharacterLine'
import { WowArmoryButton } from '@/components/modals/WowArmoryButton'
import { useWowAccent } from '@/hooks/useWowAccent'
import type { ProfileWowCharacter } from '@/hooks/useUserProfile'

/**
 * Os personagens de WoW que o jogador usou, o mais recente primeiro. O primeiro aparece aberto;
 * os outros ficam atrás de "Ver outros personagens". Cada um tem o seu "Mais detalhes", que
 * abre o Armory daquele personagem.
 */
export function WowCharacterList({ userId, characters }: { userId: string; characters: ProfileWowCharacter[] }) {
  const { t } = useTranslation()
  const accent = useWowAccent()
  const [expanded, setExpanded] = useState(false)
  const [first, ...others] = characters
  if (!first) return null

  return (
    <div className="flex flex-col gap-3" data-testid="wow-character-list">
      <CharacterEntry userId={userId} entry={first} showPlaying={others.length > 0} />

      {others.length > 0 && (
        <>
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            aria-expanded={expanded}
            className="flex h-8 items-center justify-center gap-1.5 rounded-[9px] text-[12px] font-bold text-text-secondary transition-colors hover:bg-bg-primary hover:text-text-primary cursor-pointer"
            data-testid="wow-characters-toggle"
          >
            <ChevronDown
              size={14}
              className={`transition-transform ${expanded ? 'rotate-180' : ''}`}
              style={{ color: accent }}
              aria-hidden
            />
            {expanded ? t('wow.characters.showLess') : t('wow.characters.showMore', { n: others.length })}
          </button>
          {expanded &&
            others.map((entry) => <CharacterEntry key={entry.key} userId={userId} entry={entry} showPlaying />)}
        </>
      )}
    </div>
  )
}

function CharacterEntry({
  userId,
  entry,
  showPlaying,
}: {
  userId: string
  entry: ProfileWowCharacter
  /** Só marca "Jogando agora" quando há mais de um personagem para distinguir. */
  showPlaying: boolean
}) {
  const { t } = useTranslation()

  return (
    <div className="flex flex-col gap-2" data-testid="wow-character-entry">
      {showPlaying && entry.playingNow && (
        <p className="flex items-center gap-1.5 text-[11px] font-extrabold text-text-success">
          <span aria-hidden className="size-1.5 rounded-full bg-success" />
          {t('wow.characters.playingNow')}
        </p>
      )}
      <WowCharacterLine character={entry.character} />
      <WowArmoryButton userId={userId} characterKey={entry.key} />
    </div>
  )
}
