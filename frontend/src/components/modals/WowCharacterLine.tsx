import { History, MapPin } from 'lucide-react'
import { WowClassIcon, WowFactionIcon } from '@/components/wow/WowIcons'
import { useWowAccent } from '@/hooks/useWowAccent'
import { describeWowCharacter, formatUpdatedAgo, wowClassStyle, type WowCharacter } from '@/lib/wowCharacter'
import { useTranslation } from 'react-i18next'

/**
 * Under World of Warcraft on the profile, like a channel strip of the voice panel: a stripe in
 * the class colour on the left, the class picture, a "Personagem" light, name and class, and the
 * level big on the right. Below, the race with its faction crest and the last map, then how old
 * that is: the game only saves the character on /reload and logout.
 */
export function WowCharacterLine({ character }: { character: WowCharacter }) {
  const { t } = useTranslation()
  const accent = useWowAccent()
  const style = wowClassStyle(character.classFile)
  const classColor = style?.color ?? 'var(--color-text-secondary)'
  const className = character.class || style?.label || character.classFile
  const updated = formatUpdatedAgo(character.at)

  return (
    <div
      className="relative overflow-hidden rounded-xl bg-bg-primary p-3"
      style={{ boxShadow: `inset 0 0 0 1px ${accent}55` }}
      data-testid="wow-character-line"
      aria-label={describeWowCharacter(character)}
    >
      <span aria-hidden className="absolute inset-y-0 left-0 w-[3px]" style={{ background: classColor }} />

      <div className="flex items-center gap-2.5">
        <WowClassIcon classFile={character.classFile} size={40} />
        <div className="min-w-0 flex-1">
          <p
            className="flex items-center gap-1.5 text-[10px] font-black uppercase leading-none tracking-[0.1em]"
            style={{ color: accent }}
          >
            <span aria-hidden className="size-2 shrink-0 rounded-full" style={{ background: accent, boxShadow: `0 0 8px ${accent}` }} />
            {t('wow.character')}
          </p>
          <p className="mt-1 truncate text-[15px] font-black leading-tight text-text-primary">
            <span data-testid="wow-name">{character.name}</span>{' '}
            <span className="text-xs font-bold" style={{ color: classColor }} data-testid="wow-class">
              {className}
            </span>
          </p>
        </div>
        <div className="flex shrink-0 flex-col items-center">
          <span className="text-[26px] font-black leading-none tabular-nums" style={{ color: accent }} data-testid="wow-level">
            {character.level}
          </span>
          <span className="mt-0.5 text-[8px] font-black uppercase tracking-[0.12em] text-text-muted">{t('game.levelLabel')}</span>
        </div>
      </div>

      {(character.race || character.zone) && (
        <div className="mt-2.5 flex flex-wrap gap-1.5">
          {character.race && (
            <span
              className="inline-flex h-[26px] min-w-0 items-center gap-1.5 rounded-lg bg-bg-rail px-2 text-[11.5px] font-bold text-text-primary"
              data-testid="wow-race"
            >
              <WowFactionIcon raceFile={character.raceFile} faction={character.faction} size={16} />
              <span className="truncate">{character.race}</span>
            </span>
          )}
          {character.zone && (
            <span
              className="inline-flex h-[26px] min-w-0 items-center gap-1.5 rounded-lg bg-bg-rail px-2 text-[11.5px] font-bold text-text-primary"
              title={t('wow.lastMap')}
              data-testid="wow-zone"
            >
              <MapPin size={13} className="shrink-0" style={{ color: accent }} aria-hidden />
              <span className="truncate">{character.zone}</span>
            </span>
          )}
        </div>
      )}

      {updated && (
        <p className="mt-2.5 flex items-start gap-1.5 text-[10.5px] leading-snug text-text-muted" data-testid="wow-updated">
          <History size={12} className="mt-px shrink-0" aria-hidden />
          <span className="min-w-0">
            <span className="font-bold text-text-secondary">{updated}</span> · {t('wow.updatedHint')}
          </span>
        </p>
      )}
    </div>
  )
}
