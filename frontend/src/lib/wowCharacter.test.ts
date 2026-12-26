import { describe, expect, it } from 'vitest'
import {
  describeWowCharacter,
  formatPlayTime,
  formatUpdatedAgo,
  isWowGame,
  parseOtherWowCharacters,
  parseWowCharacter,
  wowClassStyle,
  wowFaction,
} from './wowCharacter'

const raw = {
  name: 'Assefalu',
  race: 'Morto-vivo',
  raceFile: 'Scourge',
  class: 'Mago',
  classFile: 'MAGE',
  level: 10,
  zone: 'Thousand Needles',
}

describe('wowCharacter', () => {
  it('recognises the game and its editions', () => {
    expect(isWowGame('World of Warcraft')).toBe(true)
    expect(isWowGame('World of Warcraft Classic')).toBe(true)
    expect(isWowGame('Dota 2')).toBe(false)
    expect(isWowGame(null)).toBe(false)
  })

  it('finds the style of a class in any case, and nothing for unknown ones', () => {
    expect(wowClassStyle('mage')?.label).toBe('Mago')
    expect(wowClassStyle('WARLOCK')?.color).toBe('#9482C9')
    expect(wowClassStyle('NOPE')).toBeNull()
    expect(wowClassStyle(undefined)).toBeNull()
  })

  it('reads the other saved characters from the bridge, dropping invalid ones and capping them', () => {
    const others = [{ ...raw, name: 'Outro' }, { ...raw, classFile: 'HACKER' }, 'x', null]
    expect(parseOtherWowCharacters({ ...raw, others }).map((c) => c.name)).toEqual(['Outro'])
    expect(parseOtherWowCharacters(raw)).toEqual([])
    expect(parseOtherWowCharacters(null)).toEqual([])
    expect(parseOtherWowCharacters({ others: 'x' })).toEqual([])
    const many = Array.from({ length: 50 }, (_, i) => ({ ...raw, name: `P${i}` }))
    expect(parseOtherWowCharacters({ others: many })).toHaveLength(20)
  })

  it('accepts a valid character and upper-cases the class', () => {
    expect(parseWowCharacter({ ...raw, classFile: 'mage' })).toMatchObject({ name: 'Assefalu', classFile: 'MAGE', level: 10 })
  })

  it('keeps when the game saved the character, only as a positive number', () => {
    expect(parseWowCharacter({ ...raw, at: 1_790_000_000.7 })?.at).toBe(1_790_000_000)
    expect(parseWowCharacter({ ...raw, at: '1790000000' })?.at).toBeUndefined()
    expect(parseWowCharacter({ ...raw, at: -5 })?.at).toBeUndefined()
    expect(parseWowCharacter(raw)?.at).toBeUndefined()
  })

  it('says how long ago the game saved the character', () => {
    const now = 1_790_000_000_000
    const at = now / 1000
    expect(formatUpdatedAgo(at - 20, now)).toBe('Atualizado agora')
    expect(formatUpdatedAgo(at - 12 * 60, now)).toBe('Atualizado há 12 min')
    expect(formatUpdatedAgo(at - 3 * 3600 - 600, now)).toBe('Atualizado há 3 h')
    expect(formatUpdatedAgo(at - 2 * 86_400, now)).toBe('Atualizado há 2 d')
    expect(formatUpdatedAgo(undefined, now)).toBeNull()
    expect(formatUpdatedAgo(0, now)).toBeNull()
  })

  it('rejects anything that is not a usable character', () => {
    expect(parseWowCharacter(null)).toBeNull()
    expect(parseWowCharacter('x')).toBeNull()
    expect(parseWowCharacter({ ...raw, name: '' })).toBeNull()
    expect(parseWowCharacter({ ...raw, classFile: 'HACKER' })).toBeNull()
    expect(parseWowCharacter({ ...raw, level: 0 })).toBeNull()
    expect(parseWowCharacter({ ...raw, level: '10' })).toBeNull()
    expect(parseWowCharacter({ ...raw, level: 500 })).toBeNull()
  })

  it('describes the character the way the profile shows it', () => {
    expect(describeWowCharacter(parseWowCharacter(raw)!)).toBe(
      'Assefalu, Morto-vivo, Nível 10, Classe: Mago, Última vez visto em: Thousand Needles',
    )
  })

  it('finds the faction from the race, in any language, or from the faction text', () => {
    expect(wowFaction('Scourge')).toBe('Horde')
    expect(wowFaction('BloodElf')).toBe('Horde')
    expect(wowFaction('Human')).toBe('Alliance')
    expect(wowFaction('Dwarf')).toBe('Alliance')
    expect(wowFaction(undefined, 'Horda')).toBe('Horde')
    expect(wowFaction(undefined, 'Alliance')).toBe('Alliance')
    expect(wowFaction('Pandaren', 'Neutral')).toBeNull()
    expect(wowFaction(undefined)).toBeNull()
  })

  it('formats the time playing', () => {
    const now = 1_000_000 * 1000
    expect(formatPlayTime(1_000_000 - 20, now)).toBe('menos de 1 min')
    expect(formatPlayTime(1_000_000 - 35 * 60, now)).toBe('35 min')
    expect(formatPlayTime(1_000_000 - 72 * 60, now)).toBe('1 h 12 min')
    expect(formatPlayTime(1_000_000 - 120 * 60, now)).toBe('2 h')
    expect(formatPlayTime(undefined, now)).toBeNull()
  })})
