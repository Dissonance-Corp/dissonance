/**
 * O personagem de WoW (Forever) lido do Armory oficial da Blizzard pelo servidor
 * (`GET /api/users/:id/wow-armory`). Os textos dos itens já vêm no idioma da interface.
 */

export interface ArmoryItem {
  key: string
  /** Slot do jogo: HEAD, NECK, CHEST, FINGER_1, MAIN_HAND… */
  slot: string
  slotName: string
  id: number | null
  name: string
  /** POOR, COMMON, UNCOMMON, RARE, EPIC, LEGENDARY… */
  quality: string
  icon: string | null
  itemLevel: number | null
  itemLevelText: string | null
  binding: string | null
  type: string | null
  subclass: string | null
  armor: number | null
  weapon: { damage: string | null; speed: string | null; dps: string | null } | null
  stats: { text: string; color: [number, number, number]; equip: boolean }[]
  spells: string[]
  enchantments: string[]
  requirement: string | null
  durability: string | null
  sellPrice: { header: string; gold: string; silver: string; copper: string } | null
}

/** A talent with points, as the Armory tells it. */
export interface ArmoryTalent {
  id: number
  name: string
  rank: number
  description: string | null
  icon: string | null
}

export interface ArmorySpec {
  id: string
  name: string
  active: boolean
  spentPoints: number
  icon: string | null
  talents: ArmoryTalent[]
}

export interface ArmoryProfession {
  id: number | null
  name: string
  icon: string | null
  description: string | null
  skill: number
  max: number
}

export interface ArmoryRating {
  /** 2v2, 3v3, battlegrounds, shuffle ou blitz. */
  bracket: string
  rating: number
  wins: number
  losses: number
}

export interface ArmoryPvp {
  honorableKills: number
  rank: number
  ratings: ArmoryRating[]
}

export interface WowArmoryCharacter {
  name: string
  surname: string
  level: number
  averageItemLevel: number | null
  race: string
  raceEnum: string
  class: string
  classEnum: string
  /** HORDE ou ALLIANCE. */
  faction: string
  factionName: string
  guild: string | null
  /** Ex.: "JxJ". */
  ruleset: string | null
  updatedAt: string | null
  /** A página do personagem no Armory oficial. */
  url: string
  render: { background: string | null; foreground: string | null; shadow: string | null }
  items: ArmoryItem[]
  specs: ArmorySpec[]
  professions: { primaries: ArmoryProfession[]; secondaries: ArmoryProfession[] }
  pvp: ArmoryPvp | null
}

/** Coluna da esquerda, da direita e a fileira de baixo, como no Armory. */
export const ARMORY_LEFT = ['HEAD', 'NECK', 'SHOULDER', 'BACK', 'CHEST', 'SHIRT', 'TABARD', 'WRIST'] as const
export const ARMORY_RIGHT = ['HANDS', 'WAIST', 'LEGS', 'FEET', 'FINGER_1', 'FINGER_2', 'TRINKET_1', 'TRINKET_2'] as const
export const ARMORY_BOTTOM = ['MAIN_HAND', 'OFF_HAND', 'RANGED'] as const

/**
 * Which of the 15 icons of the `armory_slots.png` sprite (`scripts/make-wow-icons.mjs`) stands for
 * an empty slot, top to bottom.
 */
export const ARMORY_EMPTY_ICON_COUNT = 15
const EMPTY_ICON_INDEX: Record<string, number> = {
  HEAD: 0,
  NECK: 1,
  SHOULDER: 2,
  BACK: 3,
  CHEST: 3,
  TABARD: 4,
  SHIRT: 5,
  WRIST: 6,
  HANDS: 7,
  WAIST: 8,
  LEGS: 9,
  FEET: 10,
  FINGER_1: 11,
  FINGER_2: 11,
  TRINKET_1: 12,
  TRINKET_2: 12,
  MAIN_HAND: 13,
  RANGED: 13,
  OFF_HAND: 14,
}

export function armoryEmptyIconIndex(slot: string): number {
  return EMPTY_ICON_INDEX[slot] ?? 0
}

/** Cor da raridade, a mesma do jogo. */
const QUALITY_COLORS: Record<string, string> = {
  POOR: '#9D9D9D',
  COMMON: '#FFFFFF',
  UNCOMMON: '#1EFF00',
  RARE: '#0070DD',
  EPIC: '#A335EE',
  LEGENDARY: '#FF8000',
  ARTIFACT: '#E6CC80',
  HEIRLOOM: '#00CCFF',
}

export function armoryQualityColor(quality: string | undefined | null): string {
  return QUALITY_COLORS[(quality ?? '').toUpperCase()] ?? QUALITY_COLORS.COMMON
}

/**
 * Cada item no seu slot. Anéis e berloques que o jogo informe só como FINGER/TRINKET
 * ocupam o primeiro lugar livre.
 */
export function armorySlots(items: ArmoryItem[]): Map<string, ArmoryItem> {
  const slots = new Map<string, ArmoryItem>()
  const loose: ArmoryItem[] = []
  for (const item of items) {
    const slot = item.slot.toUpperCase()
    if (slot === 'FINGER' || slot === 'TRINKET') loose.push(item)
    else if (!slots.has(slot)) slots.set(slot, item)
  }
  for (const item of loose) {
    const base = item.slot.toUpperCase()
    const free = [`${base}_1`, `${base}_2`].find((s) => !slots.has(s))
    if (free) slots.set(free, item)
  }
  return slots
}

/** Só aceita o que veio do servidor com a forma esperada. */
export function parseArmoryCharacter(raw: unknown): WowArmoryCharacter | null {
  if (!raw || typeof raw !== 'object') return null
  const r = raw as Partial<WowArmoryCharacter>
  if (typeof r.name !== 'string' || r.name === '' || typeof r.level !== 'number') return null
  return {
    ...(r as WowArmoryCharacter),
    items: Array.isArray(r.items) ? r.items : [],
    // Respostas guardadas em cache antes das abas não trazem estes campos.
    specs: Array.isArray(r.specs) ? r.specs : [],
    professions: {
      primaries: Array.isArray(r.professions?.primaries) ? r.professions.primaries : [],
      secondaries: Array.isArray(r.professions?.secondaries) ? r.professions.secondaries : [],
    },
    pvp: r.pvp ?? null,
  }
}
