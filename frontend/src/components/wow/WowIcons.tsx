import { Gamepad2 } from 'lucide-react'
import allianceIcon from '@/images/faction_alliance.png'
import hordeIcon from '@/images/faction_horde.png'
import wowBadge from '@/images/wow_badge.png'
import { wowClassStyle, wowFaction } from '@/lib/wowCharacter'

/** Gold of the game's own interface. */
export const WOW_GOLD = '#F8B700'

/** Our badge for World of Warcraft (`scripts/make-wow-icons.mjs`), not the game's logo. */
export function WowForeverIcon({
  size = 16,
  className,
  style,
}: {
  size?: number
  className?: string
  style?: React.CSSProperties
}) {
  return (
    <img
      src={wowBadge}
      alt=""
      width={size}
      height={size}
      className={`object-contain ${className ?? ''}`}
      style={{ width: size, height: size, ...style }}
      data-testid="wow-forever-icon"
    />
  )
}

/** A class's icon in its colour; the generic one for classes we don't know. */
export function WowClassIcon({ classFile, size = 24 }: { classFile: string; size?: number }) {
  const style = wowClassStyle(classFile)
  if (!style) return <Gamepad2 size={size} aria-hidden />
  const Icon = style.icon
  return (
    <span
      className="inline-flex items-center justify-center rounded-md shrink-0"
      style={{ width: size, height: size, boxShadow: `0 0 0 1px ${style.color}`, backgroundColor: '#1B1D22' }}
    >
      <Icon size={Math.round(size * 0.65)} color={style.color} aria-hidden />
    </span>
  )
}

/** Our crest for the Horde or the Alliance, from the race. Nothing when the faction is unknown. */
export function WowFactionIcon({
  raceFile,
  faction,
  size = 24,
}: {
  raceFile?: string
  faction?: string
  size?: number
}) {
  const which = wowFaction(raceFile, faction)
  if (!which) return null
  return (
    <img
      src={which === 'Horde' ? hordeIcon : allianceIcon}
      alt=""
      width={size}
      height={size}
      className="rounded-md object-cover shrink-0"
      style={{ width: size, height: size }}
      data-faction={which}
    />
  )
}
