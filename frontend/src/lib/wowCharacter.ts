import type { LucideIcon } from 'lucide-react'
import { Cat, Crosshair, Flame, Leaf, Shield, Skull, Sparkles, Sword, Swords, Zap } from 'lucide-react'
import i18n from '@/i18n'

/** The World of Warcraft character the desktop app reads from the game's addon. */
export interface WowCharacter {
  name: string
  realm?: string
  race?: string
  raceFile?: string
  class?: string
  classFile: string
  level: number
  faction?: string
  zone?: string
  subzone?: string
  /** When the game last saved this (epoch seconds): it only writes the addon's file on /reload and logout. */
  at?: number
}

/**
 * What everyone sees in a voice channel: the game and, for WoW, the character
 * (icon next to the name, card on hover). `since` is when the game started showing (epoch seconds).
 */
export interface PresenceGame {
  game: string
  name?: string
  race?: string
  raceFile?: string
  classFile?: string
  level?: number
  faction?: string
  zone?: string
  since?: number
  /** When the game last saved the character (epoch seconds), see `WowCharacter.at`. */
  updatedAt?: number
  /** The game's Steam app id, when it runs from a Steam library (its cover shows on the card). */
  steamAppId?: number
  /** The desktop app sent the game's icon (see `gameIconUrl`). */
  icon?: boolean
}

interface WowClassStyle {
  label: string
  /** The class colour the game itself uses. */
  color: string
  icon: LucideIcon
}

// Keyed by the game's internal class name, the same in every language.
const WOW_CLASSES: Record<string, WowClassStyle> = {
  WARRIOR: { label: 'Guerreiro', color: '#C79C6E', icon: Sword },
  PALADIN: { label: 'Paladino', color: '#F58CBA', icon: Shield },
  HUNTER: { label: 'Caçador', color: '#ABD473', icon: Crosshair },
  ROGUE: { label: 'Ladino', color: '#FFF569', icon: Swords },
  PRIEST: { label: 'Sacerdote', color: '#FFFFFF', icon: Sparkles },
  SHAMAN: { label: 'Xamã', color: '#0070DE', icon: Zap },
  MAGE: { label: 'Mago', color: '#69CCF0', icon: Sparkles },
  WARLOCK: { label: 'Bruxo', color: '#9482C9', icon: Skull },
  DRUID: { label: 'Druida', color: '#FF7D0A', icon: Leaf },
  DEATHKNIGHT: { label: 'Cavaleiro da Morte', color: '#C41F3B', icon: Skull },
  MONK: { label: 'Monge', color: '#00FF96', icon: Cat },
  DEMONHUNTER: { label: 'Caçador de Demônios', color: '#A330C9', icon: Flame },
  EVOKER: { label: 'Evocador', color: '#33937F', icon: Flame },
}

export function wowClassStyle(classFile: string | undefined | null): WowClassStyle | null {
  if (!classFile) return null
  const key = classFile.toUpperCase()
  const style = WOW_CLASSES[key]
  // The class name in the UI's language (the table keeps the Portuguese one).
  return style ? { ...style, label: i18n.t(`wow.class.${key}`, { defaultValue: style.label }) } : null
}

export type WowFaction = 'Horde' | 'Alliance'

const HORDE_RACES = new Set(['ORC', 'SCOURGE', 'TAUREN', 'TROLL', 'BLOODELF', 'GOBLIN', 'NIGHTBORNE', 'HIGHMOUNTAINTAUREN', 'MAGHARORC', 'ZANDALARITROLL', 'VULPERA'])
const ALLIANCE_RACES = new Set(['HUMAN', 'DWARF', 'NIGHTELF', 'GNOME', 'DRAENEI', 'WORGEN', 'VOIDELF', 'LIGHTFORGEDDRAENEI', 'DARKIRONDWARF', 'KULTIRAN', 'MECHAGNOME'])

/** The faction, from the race (same in every language) or, failing that, the faction text. */
export function wowFaction(raceFile: string | undefined | null, faction?: string | null): WowFaction | null {
  const race = (raceFile ?? '').toUpperCase()
  if (HORDE_RACES.has(race)) return 'Horde'
  if (ALLIANCE_RACES.has(race)) return 'Alliance'
  const f = (faction ?? '').toLowerCase()
  if (f === 'horde' || f === 'horda') return 'Horde'
  if (f === 'alliance' || f === 'aliança' || f === 'alianca') return 'Alliance'
  return null
}

/** "1 h 12 min", "35 min" or "menos de 1 min", from a start moment in epoch seconds. */
export function formatPlayTime(sinceSeconds: number | undefined | null, nowMs: number = Date.now()): string | null {
  if (typeof sinceSeconds !== 'number' || !Number.isFinite(sinceSeconds)) return null
  const minutes = Math.max(0, Math.floor((nowMs / 1000 - sinceSeconds) / 60))
  if (minutes < 1) return i18n.t('game.lessThanMinute')
  const h = Math.floor(minutes / 60)
  const m = minutes % 60
  if (h === 0) return i18n.t('game.minutes', { m })
  return m === 0 ? i18n.t('game.hours', { h }) : i18n.t('game.hoursMinutes', { h, m })
}

/**
 * "Atualizado há 12 min" / "Atualizado agora", from when the game saved the character (epoch
 * seconds). The game only writes it on /reload and logout, so level and map can be older.
 */
export function formatUpdatedAgo(atSeconds: number | undefined | null, nowMs: number = Date.now()): string | null {
  if (typeof atSeconds !== 'number' || !Number.isFinite(atSeconds) || atSeconds <= 0) return null
  const minutes = Math.max(0, Math.floor((nowMs / 1000 - atSeconds) / 60))
  if (minutes < 1) return i18n.t('wow.updatedNow')
  const hours = Math.floor(minutes / 60)
  const ago =
    hours === 0
      ? i18n.t('game.minutes', { m: minutes })
      : hours < 24
        ? i18n.t('game.hours', { h: hours })
        : i18n.t('wow.days', { d: Math.floor(hours / 24) })
  return i18n.t('wow.updatedAgo', { ago })
}

/** True for "World of Warcraft" and its editions (Classic, ...). */
export function isWowGame(game: string | undefined | null): boolean {
  return typeof game === 'string' && game.toLowerCase().startsWith('world of warcraft')
}

/** "WoW: Forever: Assefalu, Morto-vivo, Nível 10, Classe: Mago, Última vez visto em: Thousand Needles". */
export function describeWowCharacter(character: WowCharacter): string {
  const parts = [character.name]
  if (character.race) parts.push(character.race)
  parts.push(i18n.t('game.level', { n: character.level }))
  parts.push(i18n.t('wow.classLabel', { class: character.class || wowClassStyle(character.classFile)?.label || character.classFile }))
  if (character.zone) parts.push(i18n.t('wow.lastSeen', { zone: character.zone }))
  return parts.join(', ')
}

/**
 * The player's other saved characters that the desktop app sends along with the one played
 * last (`others`), each checked like the main one. Capped, since it goes to the server.
 */
export function parseOtherWowCharacters(raw: unknown, limit = 20): WowCharacter[] {
  const others = raw && typeof raw === 'object' ? (raw as { others?: unknown }).others : null
  if (!Array.isArray(others)) return []
  return others
    .slice(0, limit)
    .map(parseWowCharacter)
    .filter((c): c is WowCharacter => c !== null)
}

/** Checks what came from the desktop bridge before it is sent anywhere. */
export function parseWowCharacter(raw: unknown): WowCharacter | null {
  if (!raw || typeof raw !== 'object') return null
  const r = raw as Record<string, unknown>
  const text = (v: unknown) => (typeof v === 'string' ? v : undefined)
  const level = typeof r.level === 'number' ? Math.trunc(r.level) : NaN
  if (typeof r.name !== 'string' || r.name === '' || typeof r.classFile !== 'string') return null
  if (!wowClassStyle(r.classFile) || !Number.isFinite(level) || level < 1 || level > 200) return null
  return {
    name: r.name,
    realm: text(r.realm),
    race: text(r.race),
    raceFile: text(r.raceFile),
    class: text(r.class),
    classFile: r.classFile.toUpperCase(),
    level,
    faction: text(r.faction),
    zone: text(r.zone),
    subzone: text(r.subzone),
    at: typeof r.at === 'number' && Number.isFinite(r.at) && r.at > 0 ? Math.trunc(r.at) : undefined,
  }
}
